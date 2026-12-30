//! TIPO 提示词优化参数（ComfyUI `z-tipo-extension` 的 `TIPO` 节点）与中文说明元数据。
//!
//! 默认值与用户工作流 `moss-image.json` 一致：`tag_length`/`nl_length` = `short`、`seed` = 1044、
//! `device` = `cpu`、`temperature` = 0.5、`top_p` = 0.95、`min_p` = 0.05、`top_k` = 80。
//! 中文标签 / 说明集中在本模块，界面与单测共用。

use serde::{Deserialize, Serialize};

pub const DEFAULT_TIPO_MODEL: &str = "KBlueLeaf/TIPO-v2.1-1B-A200M | TIPO-v2.1-1B-A200M-f16.gguf";

pub const DEFAULT_TIPO_FORMAT: &str = "<|special|>,\n<|characters|>, <|copyrights|>,\n<|artist|>,\n\n<|general|>,\n\n<|extended|>.\n\n<|quality|>, <|meta|>, <|rating|>";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TipoParams {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_tipo_model")]
    pub tipo_model: String,
    #[serde(default = "default_tipo_format")]
    pub format: String,
    #[serde(default)]
    pub nl_prompt: String,
    #[serde(default)]
    pub ban_tags: String,
    #[serde(default = "default_temperature")]
    pub temperature: f64,
    #[serde(default = "default_top_p")]
    pub top_p: f64,
    #[serde(default = "default_min_p")]
    pub min_p: f64,
    #[serde(default = "default_top_k")]
    pub top_k: i64,
    #[serde(default = "default_tag_length")]
    pub tag_length: String,
    #[serde(default = "default_nl_length")]
    pub nl_length: String,
    #[serde(default = "default_tipo_seed")]
    pub seed: f64,
    #[serde(default)]
    pub randomize_seed: bool,
    #[serde(default = "default_device")]
    pub device: String,
    #[serde(default = "default_output")]
    pub output: String,
    #[serde(default = "default_size_mode")]
    pub size_mode: String,
    #[serde(default = "default_tipo_width")]
    pub width: i64,
    #[serde(default = "default_tipo_height")]
    pub height: i64,
}

fn default_true() -> bool {
    true
}
fn default_tipo_model() -> String {
    DEFAULT_TIPO_MODEL.to_owned()
}
fn default_tipo_format() -> String {
    DEFAULT_TIPO_FORMAT.to_owned()
}
fn default_temperature() -> f64 {
    0.5
}
fn default_top_p() -> f64 {
    0.95
}
fn default_min_p() -> f64 {
    0.05
}
fn default_top_k() -> i64 {
    80
}
fn default_tag_length() -> String {
    "short".to_owned()
}
fn default_nl_length() -> String {
    "short".to_owned()
}
fn default_tipo_seed() -> f64 {
    1044.0
}
fn default_device() -> String {
    "cpu".to_owned()
}
fn default_output() -> String {
    "prompt".to_owned()
}
fn default_size_mode() -> String {
    "follow".to_owned()
}
fn default_tipo_width() -> i64 {
    1024
}
fn default_tipo_height() -> i64 {
    1360
}

impl Default for TipoParams {
    fn default() -> Self {
        Self {
            enabled: true,
            tipo_model: default_tipo_model(),
            format: default_tipo_format(),
            nl_prompt: String::new(),
            ban_tags: String::new(),
            temperature: default_temperature(),
            top_p: default_top_p(),
            min_p: default_min_p(),
            top_k: default_top_k(),
            tag_length: default_tag_length(),
            nl_length: default_nl_length(),
            seed: default_tipo_seed(),
            randomize_seed: false,
            device: default_device(),
            output: default_output(),
            size_mode: default_size_mode(),
            width: default_tipo_width(),
            height: default_tipo_height(),
        }
    }
}

impl TipoParams {
    /// TIPO 的 `width` / `height` 只用于提示宽高比（节点内部 `aspect_ratio = width / height`），
    /// 不改变实际出图尺寸。`size_mode = "follow"` 时跟随当前工作流宽高，`"custom"` 用自定义宽高。
    pub fn resolve_size(&self, base_width: i64, base_height: i64) -> (i64, i64) {
        if self.size_mode == "custom" {
            (self.width.clamp(64, 16384), self.height.clamp(64, 16384))
        } else {
            (base_width.max(1), base_height.max(1))
        }
    }

    pub fn resolved_seed(&self) -> i64 {
        crate::workflow::resolve_seed(self.seed, self.randomize_seed)
    }

    /// 夹取数值范围（UI 输入与反序列化后都调用，避免 ComfyUI 400）。
    pub fn clamp(&mut self) {
        self.temperature = self.temperature.clamp(0.0, 2.0);
        self.top_p = self.top_p.clamp(0.0, 1.0);
        self.min_p = self.min_p.clamp(0.0, 1.0);
        self.top_k = self.top_k.clamp(0, 1000);
        self.width = self.width.clamp(64, 16384);
        self.height = self.height.clamp(64, 16384);
        self.seed = self.seed.clamp(0.0, crate::workflow::MAX_SEED);
        if !is_tipo_length(&self.tag_length) {
            self.tag_length = default_tag_length();
        }
        if !is_tipo_length(&self.nl_length) {
            self.nl_length = default_nl_length();
        }
        if !is_tipo_output(&self.output) {
            self.output = default_output();
        }
        if self.size_mode != "follow" && self.size_mode != "custom" {
            self.size_mode = default_size_mode();
        }
        if self.tipo_model.trim().is_empty() {
            self.tipo_model = default_tipo_model();
        }
        if self.device.trim().is_empty() {
            self.device = default_device();
        }
    }
}

pub struct TipoOutputOption {
    pub value: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
}

/// TIPO 的 6 个输出口（索引顺序与节点 `prompt_outputs()` 一致）。
pub const TIPO_OUTPUT_OPTIONS: [TipoOutputOption; 6] = [
    TipoOutputOption {
        value: "prompt",
        label: "prompt（完整扩写，推荐）",
        hint: "格式化后的 TIPO 扩写结果（工作流默认接这个口）",
    },
    TipoOutputOption {
        value: "user_prompt",
        label: "user_prompt（仅格式化用户输入）",
        hint: "只按输出格式整理用户输入，不做 TIPO 扩写",
    },
    TipoOutputOption {
        value: "unformatted_prompt",
        label: "unformatted_prompt（未格式化扩写）",
        hint: "TIPO 扩写后的标签 + 自然语言，不带格式模板",
    },
    TipoOutputOption {
        value: "unformatted_user_prompt",
        label: "unformatted_user_prompt（原始输入）",
        hint: "用户输入的原始标签 + 自然语言",
    },
    TipoOutputOption {
        value: "tag_prompt",
        label: "tag_prompt（仅标签）",
        hint: "只输出标签部分（逗号分隔）",
    },
    TipoOutputOption {
        value: "nl_prompt",
        label: "nl_prompt（仅自然语言）",
        hint: "只输出自然语言描述部分",
    },
];

pub fn is_tipo_output(value: &str) -> bool {
    TIPO_OUTPUT_OPTIONS
        .iter()
        .any(|option| option.value == value)
}

pub fn tipo_output_index(output: &str) -> i64 {
    TIPO_OUTPUT_OPTIONS
        .iter()
        .position(|option| option.value == output)
        .map(|index| index as i64)
        .unwrap_or(0)
}

pub fn tipo_output_label(output: &str) -> &'static str {
    TIPO_OUTPUT_OPTIONS
        .iter()
        .find(|option| option.value == output)
        .map(|option| option.label)
        .unwrap_or(TIPO_OUTPUT_OPTIONS[0].label)
}

pub struct TipoLengthOption {
    pub value: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
}

pub const TIPO_LENGTH_OPTIONS: [TipoLengthOption; 4] = [
    TipoLengthOption {
        value: "very_short",
        label: "很短",
        hint: "扩写幅度最小，尽量保留原意",
    },
    TipoLengthOption {
        value: "short",
        label: "短",
        hint: "适度扩写（工作流默认）",
    },
    TipoLengthOption {
        value: "long",
        label: "长",
        hint: "较充分扩写",
    },
    TipoLengthOption {
        value: "very_long",
        label: "很长",
        hint: "最大幅度扩写，标签最多",
    },
];

pub fn is_tipo_length(value: &str) -> bool {
    TIPO_LENGTH_OPTIONS
        .iter()
        .any(|option| option.value == value)
}

pub fn tipo_length_label(value: &str) -> &str {
    TIPO_LENGTH_OPTIONS
        .iter()
        .find(|option| option.value == value)
        .map(|option| option.label)
        .unwrap_or(value)
}

pub struct TipoFieldHint {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
}

/// 每个参数的中文标签与中文说明（界面字段下方说明 / 悬停 tooltip / 单测共用）。
pub const TIPO_FIELD_HINTS: [TipoFieldHint; 15] = [
    TipoFieldHint {
        key: "enabled",
        label: "启用 TIPO",
        hint: "生成前用 TIPO 小模型把提示词扩写得更完整（需 ComfyUI 已安装 z-tipo-extension）",
    },
    TipoFieldHint {
        key: "tipoModel",
        label: "TIPO 模型",
        hint: "本地运行的提示词扩写模型（GGUF）；越大越慢、效果越好",
    },
    TipoFieldHint {
        key: "output",
        label: "优化结果输出",
        hint: "选择 TIPO 6 个输出口中的哪一个接入正向提示词",
    },
    TipoFieldHint {
        key: "nlPrompt",
        label: "自然语言提示（nl_prompt）",
        hint: "与正向提示词（tags）分开写的自然语言描述，可留空；会一起参与扩写，# 开头的行会被忽略",
    },
    TipoFieldHint {
        key: "banTags",
        label: "禁用标签",
        hint: "逗号分隔要排除的标签，扩写时不会出现；支持正则",
    },
    TipoFieldHint {
        key: "format",
        label: "输出格式",
        hint: "用 <|special|> <|characters|> <|copyrights|> <|artist|> <|general|> <|extended|> <|quality|> <|meta|> <|rating|> 占位符决定各分类标签的输出顺序与换行；删掉某占位符即不输出该类；含 <|generated|> 时额外生成自然语言段",
    },
    TipoFieldHint {
        key: "size",
        label: "宽 / 高",
        hint: "TIPO 只用宽高比（宽 ÷ 高）提示构图比例，不改变实际出图尺寸；默认跟随当前页签的宽高",
    },
    TipoFieldHint {
        key: "temperature",
        label: "温度",
        hint: "采样随机性（0–2）：越高越发散，越低越保守",
    },
    TipoFieldHint {
        key: "topP",
        label: "核采样 Top-P",
        hint: "只从累计概率达到该值的候选词中采样（0–1）",
    },
    TipoFieldHint {
        key: "minP",
        label: "最小概率 Min-P",
        hint: "过滤掉相对概率低于该值的候选词（0–1）",
    },
    TipoFieldHint {
        key: "topK",
        label: "Top-K",
        hint: "每步只保留概率最高的 K 个候选词",
    },
    TipoFieldHint {
        key: "tagLength",
        label: "标签长度",
        hint: "控制 TIPO 扩写标签的数量档位：很短 / 短 / 长 / 很长",
    },
    TipoFieldHint {
        key: "nlLength",
        label: "自然语言长度",
        hint: "控制扩写出的自然语言描述长度档位：很短 / 短 / 长 / 很长",
    },
    TipoFieldHint {
        key: "seed",
        label: "种子",
        hint: "固定种子可复现同一份扩写结果；勾选随机则每次不同",
    },
    TipoFieldHint {
        key: "device",
        label: "设备",
        hint: "TIPO 推理设备：cpu 不占显存（与工作流一致），cuda 更快但会占显存",
    },
];

pub fn tipo_field_hint(key: &str) -> (&'static str, &'static str) {
    TIPO_FIELD_HINTS
        .iter()
        .find(|field| field.key == key)
        .map(|field| (field.label, field.hint))
        .unwrap_or(("", ""))
}

/// `SkipLayerGuidanceDiTSimple` 参数（Moss 工作流 `Uncond skip (empty = off)`）。
/// 节点只在 uncond（负面）分支跳过指定层；`double_layers` 与 `single_layers` 都为空时等价于关闭。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkipLayerParams {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub double_layers: String,
    #[serde(default = "default_single_layers")]
    pub single_layers: String,
    #[serde(default)]
    pub start_percent: f64,
    #[serde(default = "default_one")]
    pub end_percent: f64,
}

fn default_single_layers() -> String {
    "22".to_owned()
}
fn default_one() -> f64 {
    1.0
}

impl Default for SkipLayerParams {
    fn default() -> Self {
        Self {
            enabled: true,
            double_layers: String::new(),
            single_layers: default_single_layers(),
            start_percent: 0.0,
            end_percent: default_one(),
        }
    }
}

impl SkipLayerParams {
    pub fn clamp(&mut self) {
        self.start_percent = self.start_percent.clamp(0.0, 1.0);
        self.end_percent = self.end_percent.clamp(0.0, 1.0);
    }

    pub fn has_layers(&self) -> bool {
        !parse_skip_layers(&self.double_layers).is_empty()
            || !parse_skip_layers(&self.single_layers).is_empty()
    }

    /// 是否真正启用（开关打开且至少填了一个层号）。
    pub fn is_active(&self) -> bool {
        self.enabled && self.has_layers()
    }
}

/// 与节点 `re.findall(r'\d+', text)` 一致：提取文本里的整数层号。
pub fn parse_skip_layers(text: &str) -> Vec<i64> {
    let mut layers = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            current.push(ch);
        } else if !current.is_empty() {
            if let Ok(value) = current.parse::<i64>() {
                layers.push(value);
            }
            current.clear();
        }
    }
    if !current.is_empty() {
        if let Ok(value) = current.parse::<i64>() {
            layers.push(value);
        }
    }
    layers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_moss_workflow_json() {
        let params = TipoParams::default();
        assert!(params.enabled);
        assert_eq!(
            params.tipo_model,
            "KBlueLeaf/TIPO-v2.1-1B-A200M | TIPO-v2.1-1B-A200M-f16.gguf"
        );
        assert_eq!(
            params.format,
            "<|special|>,\n<|characters|>, <|copyrights|>,\n<|artist|>,\n\n<|general|>,\n\n<|extended|>.\n\n<|quality|>, <|meta|>, <|rating|>"
        );
        assert_eq!(params.temperature, 0.5);
        assert_eq!(params.top_p, 0.95);
        assert_eq!(params.min_p, 0.05);
        assert_eq!(params.top_k, 80);
        assert_eq!(params.tag_length, "short");
        assert_eq!(params.nl_length, "short");
        assert_eq!(params.seed, 1044.0);
        assert!(!params.randomize_seed);
        assert_eq!(params.device, "cpu");
        assert_eq!(params.output, "prompt");
        assert_eq!(params.size_mode, "follow");
        assert!(params.nl_prompt.is_empty());
        assert!(params.ban_tags.is_empty());
    }

    #[test]
    fn output_indices_match_tipo_node_ports() {
        assert_eq!(tipo_output_index("prompt"), 0);
        assert_eq!(tipo_output_index("user_prompt"), 1);
        assert_eq!(tipo_output_index("unformatted_prompt"), 2);
        assert_eq!(tipo_output_index("unformatted_user_prompt"), 3);
        assert_eq!(tipo_output_index("tag_prompt"), 4);
        assert_eq!(tipo_output_index("nl_prompt"), 5);
        assert_eq!(tipo_output_index("bogus"), 0);
        assert!(is_tipo_output("tag_prompt"));
        assert!(!is_tipo_output("bogus"));
        assert!(tipo_output_label("nl_prompt").starts_with("nl_prompt"));
    }

    #[test]
    fn resolve_size_follows_base_or_uses_custom() {
        let mut params = TipoParams::default();
        assert_eq!(params.resolve_size(832, 1216), (832, 1216));
        params.size_mode = "custom".to_owned();
        params.width = 512;
        params.height = 768;
        assert_eq!(params.resolve_size(832, 1216), (512, 768));
        params.width = 1;
        params.height = 99999;
        assert_eq!(params.resolve_size(832, 1216), (64, 16384));
    }

    #[test]
    fn clamp_repairs_out_of_range_values() {
        let mut params = TipoParams {
            temperature: 9.0,
            top_p: -1.0,
            min_p: 2.0,
            top_k: -5,
            tag_length: "bogus".to_owned(),
            nl_length: "".to_owned(),
            output: "nope".to_owned(),
            size_mode: "weird".to_owned(),
            width: 0,
            height: 999999,
            tipo_model: "  ".to_owned(),
            device: "".to_owned(),
            seed: -3.0,
            ..TipoParams::default()
        };
        params.clamp();
        assert_eq!(params.temperature, 2.0);
        assert_eq!(params.top_p, 0.0);
        assert_eq!(params.min_p, 1.0);
        assert_eq!(params.top_k, 0);
        assert_eq!(params.tag_length, "short");
        assert_eq!(params.nl_length, "short");
        assert_eq!(params.output, "prompt");
        assert_eq!(params.size_mode, "follow");
        assert_eq!(params.width, 64);
        assert_eq!(params.height, 16384);
        assert_eq!(params.tipo_model, DEFAULT_TIPO_MODEL);
        assert_eq!(params.device, "cpu");
        assert_eq!(params.seed, 0.0);
    }

    #[test]
    fn json_roundtrip_and_missing_fields_default() {
        let params = TipoParams::default();
        let value = serde_json::to_value(&params).unwrap();
        assert_eq!(value["tipoModel"], DEFAULT_TIPO_MODEL);
        assert_eq!(value["tagLength"], "short");
        assert_eq!(value["randomizeSeed"], false);
        assert_eq!(value["sizeMode"], "follow");
        let parsed: TipoParams = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(parsed, TipoParams::default());
        let partial: TipoParams =
            serde_json::from_value(serde_json::json!({"enabled": false, "topK": 40})).unwrap();
        assert!(!partial.enabled);
        assert_eq!(partial.top_k, 40);
        assert_eq!(partial.temperature, 0.5);
    }

    #[test]
    fn field_hints_cover_every_tipo_parameter() {
        for key in [
            "enabled",
            "tipoModel",
            "output",
            "nlPrompt",
            "banTags",
            "format",
            "size",
            "temperature",
            "topP",
            "minP",
            "topK",
            "tagLength",
            "nlLength",
            "seed",
            "device",
        ] {
            let (label, hint) = tipo_field_hint(key);
            assert!(!label.is_empty(), "missing label for {key}");
            assert!(!hint.is_empty(), "missing hint for {key}");
        }
        for field in TIPO_FIELD_HINTS {
            assert!(!field.hint.is_empty());
        }
    }

    #[test]
    fn skip_layer_defaults_and_activity() {
        let params = SkipLayerParams::default();
        assert!(params.enabled);
        assert!(params.double_layers.is_empty());
        assert_eq!(params.single_layers, "22");
        assert_eq!(params.start_percent, 0.0);
        assert_eq!(params.end_percent, 1.0);
        assert!(params.is_active());
        let mut empty = params.clone();
        empty.single_layers = " , ".to_owned();
        assert!(!empty.has_layers());
        assert!(!empty.is_active());
        let mut disabled = params.clone();
        disabled.enabled = false;
        assert!(!disabled.is_active());
        assert_eq!(parse_skip_layers("7, 8, 9"), vec![7, 8, 9]);
        assert_eq!(parse_skip_layers("single 22 and 23"), vec![22, 23]);
        assert!(parse_skip_layers("").is_empty());
    }
}
