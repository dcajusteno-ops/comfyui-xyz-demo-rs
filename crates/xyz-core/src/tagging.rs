//! S2.11 图片识别（WD14 / CL 打标）领域逻辑。
//!
//! 对齐前端 `lib/wd14Workflow.ts`、`lib/workflowBuilders.ts`（CL 单图 / CL 批量 / WD 批量）、
//! `hooks/useTagging.ts` 默认值与 `lib/promptAppend.ts` 的追加去重规则。

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::mobile::build_wd14_workflow;
use crate::workflow::{ComfyPrompt, WfMeta, WfNode};

pub const DEFAULT_TAG_IMAGE_FOLDER: &str = r"F:\AI_lora\lora-data-img\tag-cs";
pub const DEFAULT_TAG_OUTPUT_FOLDER: &str = "./ComfyUI-tag/cs";
pub const DEFAULT_WD_MODEL: &str = "wd-v1-4-moat-tagger-v2";
pub const DEFAULT_CL_MODEL: &str = "cl_tagger/cl_tagger_1_02.onnx";
pub const DEFAULT_CL_CATEGORIES: &str =
    "rating,artist,general,character,copyright,meta,model,quality";

/// 图片识别面板的 5 个 tab（顺序与前端一致）。
pub const TAGGING_TABS: [(&str, &str); 5] = [
    ("single", "WD 单图"),
    ("cl_single", "CL 单图"),
    ("cl_batch", "CL 批量"),
    ("wd_batch", "WD 批量"),
    ("mobile_sync", "手机同步"),
];

pub fn is_tagging_tab(id: &str) -> bool {
    TAGGING_TABS.iter().any(|(value, _)| *value == id)
}

fn default_true() -> bool {
    true
}

fn default_device() -> String {
    "GPU".to_owned()
}

fn default_wd_model() -> String {
    DEFAULT_WD_MODEL.to_owned()
}

fn default_wd_threshold() -> f64 {
    0.35
}

fn default_wd_character_threshold() -> f64 {
    0.85
}

fn default_cl_model() -> String {
    DEFAULT_CL_MODEL.to_owned()
}

fn default_cl_general() -> f64 {
    0.55
}

fn default_cl_character() -> f64 {
    0.6
}

fn default_cl_categories() -> String {
    DEFAULT_CL_CATEGORIES.to_owned()
}

fn default_tag_image_folder() -> String {
    DEFAULT_TAG_IMAGE_FOLDER.to_owned()
}

fn default_tag_output_folder() -> String {
    DEFAULT_TAG_OUTPUT_FOLDER.to_owned()
}

fn default_prepend() -> String {
    "cs".to_owned()
}

fn default_run_count() -> i64 {
    20
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wd14Params {
    #[serde(default)]
    pub image_name: String,
    #[serde(default = "default_wd_model")]
    pub model: String,
    #[serde(default = "default_wd_threshold")]
    pub threshold: f64,
    #[serde(default = "default_wd_character_threshold")]
    pub character_threshold: f64,
    #[serde(default = "default_true")]
    pub replace_underscore: bool,
    #[serde(default = "default_true")]
    pub trailing_comma: bool,
    #[serde(default)]
    pub exclude_tags: String,
    #[serde(default = "default_device")]
    pub device: String,
}

impl Default for Wd14Params {
    fn default() -> Self {
        Self {
            image_name: String::new(),
            model: default_wd_model(),
            threshold: default_wd_threshold(),
            character_threshold: default_wd_character_threshold(),
            replace_underscore: true,
            trailing_comma: true,
            exclude_tags: String::new(),
            device: default_device(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClSingleParams {
    #[serde(default)]
    pub image_name: String,
    #[serde(default = "default_cl_model")]
    pub model_name: String,
    #[serde(default = "default_cl_general")]
    pub general: f64,
    #[serde(default = "default_cl_character")]
    pub character: f64,
    #[serde(default = "default_true")]
    pub replace_space: bool,
    #[serde(default = "default_cl_categories")]
    pub categories: String,
    #[serde(default)]
    pub exclude_tags: String,
    #[serde(default = "default_device")]
    pub session_method: String,
}

impl Default for ClSingleParams {
    fn default() -> Self {
        Self {
            image_name: String::new(),
            model_name: default_cl_model(),
            general: default_cl_general(),
            character: default_cl_character(),
            replace_space: true,
            categories: default_cl_categories(),
            exclude_tags: String::new(),
            session_method: default_device(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClBatchParams {
    #[serde(default = "default_tag_image_folder")]
    pub image_folder: String,
    #[serde(default = "default_tag_output_folder")]
    pub output_folder: String,
    #[serde(default = "default_prepend")]
    pub prepend_text: String,
    #[serde(default = "default_run_count")]
    pub run_count: i64,
    #[serde(default = "default_cl_model")]
    pub model_name: String,
    #[serde(default = "default_cl_general")]
    pub general: f64,
    #[serde(default = "default_cl_character")]
    pub character: f64,
    #[serde(default = "default_true")]
    pub replace_space: bool,
    #[serde(default = "default_cl_categories")]
    pub categories: String,
    #[serde(default)]
    pub exclude_tags: String,
    #[serde(default = "default_device")]
    pub session_method: String,
}

impl Default for ClBatchParams {
    fn default() -> Self {
        Self {
            image_folder: default_tag_image_folder(),
            output_folder: default_tag_output_folder(),
            prepend_text: default_prepend(),
            run_count: default_run_count(),
            model_name: default_cl_model(),
            general: default_cl_general(),
            character: default_cl_character(),
            replace_space: true,
            categories: default_cl_categories(),
            exclude_tags: String::new(),
            session_method: default_device(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WdBatchParams {
    #[serde(default = "default_tag_image_folder")]
    pub image_folder: String,
    #[serde(default = "default_tag_output_folder")]
    pub output_folder: String,
    #[serde(default = "default_prepend")]
    pub prepend_text: String,
    #[serde(default = "default_run_count")]
    pub run_count: i64,
    #[serde(default = "default_wd_model")]
    pub model: String,
    #[serde(default = "default_wd_threshold")]
    pub threshold: f64,
    #[serde(default = "default_wd_character_threshold")]
    pub character_threshold: f64,
    #[serde(default)]
    pub replace_underscore: bool,
    #[serde(default)]
    pub trailing_comma: bool,
    #[serde(default)]
    pub exclude_tags: String,
    #[serde(default = "default_device")]
    pub device: String,
}

impl Default for WdBatchParams {
    fn default() -> Self {
        Self {
            image_folder: default_tag_image_folder(),
            output_folder: default_tag_output_folder(),
            prepend_text: default_prepend(),
            run_count: default_run_count(),
            model: default_wd_model(),
            threshold: default_wd_threshold(),
            character_threshold: default_wd_character_threshold(),
            replace_underscore: false,
            trailing_comma: false,
            exclude_tags: String::new(),
            device: default_device(),
        }
    }
}

fn node(class_type: &str, title: &str, inputs: Value) -> WfNode {
    WfNode {
        class_type: class_type.to_owned(),
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        meta: Some(WfMeta {
            title: title.to_owned(),
        }),
    }
}

fn link(id: &str, slot: i64) -> Value {
    Value::Array(vec![Value::String(id.to_owned()), Value::from(slot)])
}

fn save_tags_node() -> WfNode {
    node(
        "> Save Text",
        "Save Tags",
        json!({
            "text": link("2", 0),
            "filename_opt": "tag_temp",
            "filename_prefix": "",
            "folder": "tagging",
        }),
    )
}

fn preview_node() -> WfNode {
    node(
        "PreviewImage",
        "Preview Image",
        json!({ "images": link("1", 0) }),
    )
}

/// WD14 单图工作流（复用 `mobile::build_wd14_workflow`，保证与手机同步同一份定义）。
pub fn build_wd14_prompt(params: &Wd14Params) -> ComfyPrompt {
    let map = serde_json::to_value(params)
        .ok()
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    let value = build_wd14_workflow(&map, &params.image_name);
    serde_json::from_value(value).unwrap_or_default()
}

/// CL 单图工作流（对齐 `buildClSinglePrompt`）。
pub fn build_cl_single_prompt(params: &ClSingleParams) -> ComfyPrompt {
    let mut prompt = ComfyPrompt::new();
    prompt.insert(
        "1".to_owned(),
        node(
            "LoadImage",
            "Load Image",
            json!({ "image": params.image_name }),
        ),
    );
    prompt.insert(
        "2".to_owned(),
        node(
            "cl_tagger_mira",
            "CL Tagger",
            json!({
                "image": link("1", 0),
                "model_name": params.model_name,
                "general": params.general,
                "character": params.character,
                "replace_space": params.replace_space,
                "categories": params.categories,
                "exclude_tags": params.exclude_tags,
                "session_method": params.session_method,
            }),
        ),
    );
    prompt.insert("3".to_owned(), preview_node());
    prompt.insert("4".to_owned(), save_tags_node());
    prompt
}

fn batch_load_node(image_folder: &str, index: i64) -> WfNode {
    node(
        "> Load Image From Folder",
        "> Load Image From Folder",
        json!({ "index": index, "image_folder": image_folder }),
    )
}

fn batch_prepend_node(prepend_text: &str) -> WfNode {
    node("> Text", "Prepend Text", json!({ "text": prepend_text }))
}

fn batch_concat_node(tagger_node: &str) -> WfNode {
    node(
        "Text Concatenate",
        "Text Concatenate",
        json!({
            "text_a": link("19", 0),
            "text_b": link(tagger_node, 0),
            "delimiter": ", ",
            "clean_whitespace": "false",
        }),
    )
}

fn batch_save_text_node(output_folder: &str) -> WfNode {
    node(
        "> Save Text",
        "> Save Text",
        json!({
            "text": link("16", 0),
            "filename_opt": link("15", 1),
            "filename_prefix": "_",
            "folder": output_folder,
        }),
    )
}

fn batch_save_image_node(output_folder: &str) -> WfNode {
    node(
        "> Save Image",
        "> Save Image",
        json!({
            "images": link("15", 0),
            "filename_opt": link("15", 1),
            "filename_prefix": "_",
            "folder": output_folder,
            "overwrite_warning": false,
            "include_metadata": true,
            "extension": "png",
            "quality": 95,
        }),
    )
}

/// CL 批量工作流（对齐 `buildClBatchPrompt`）。
pub fn build_cl_batch_prompt(params: &ClBatchParams, index: i64) -> ComfyPrompt {
    let mut prompt = ComfyPrompt::new();
    prompt.insert(
        "15".to_owned(),
        batch_load_node(&params.image_folder, index),
    );
    prompt.insert(
        "1".to_owned(),
        node(
            "cl_tagger_mira",
            "CL Tagger",
            json!({
                "image": link("15", 0),
                "model_name": params.model_name,
                "general": params.general,
                "character": params.character,
                "replace_space": params.replace_space,
                "categories": params.categories,
                "exclude_tags": params.exclude_tags,
                "session_method": params.session_method,
            }),
        ),
    );
    prompt.insert("19".to_owned(), batch_prepend_node(&params.prepend_text));
    prompt.insert("16".to_owned(), batch_concat_node("1"));
    prompt.insert("14".to_owned(), batch_save_text_node(&params.output_folder));
    prompt.insert(
        "13".to_owned(),
        batch_save_image_node(&params.output_folder),
    );
    prompt
}

/// WD 批量工作流（对齐 `buildWdBatchPrompt`）。
pub fn build_wd_batch_prompt(params: &WdBatchParams, index: i64) -> ComfyPrompt {
    let mut inputs = Map::new();
    inputs.insert("image".to_owned(), link("15", 0));
    inputs.insert("model".to_owned(), json!(params.model));
    inputs.insert("threshold".to_owned(), json!(params.threshold));
    inputs.insert(
        "character_threshold".to_owned(),
        json!(params.character_threshold),
    );
    inputs.insert(
        "replace_underscore".to_owned(),
        json!(params.replace_underscore),
    );
    inputs.insert("trailing_comma".to_owned(), json!(params.trailing_comma));
    inputs.insert("exclude_tags".to_owned(), json!(params.exclude_tags));
    if !params.device.is_empty() {
        inputs.insert("device".to_owned(), json!(params.device));
    }

    let mut prompt = ComfyPrompt::new();
    prompt.insert(
        "15".to_owned(),
        batch_load_node(&params.image_folder, index),
    );
    prompt.insert(
        "37".to_owned(),
        node("WD14Tagger|pysssss", "WD14 Tagger", Value::Object(inputs)),
    );
    prompt.insert("19".to_owned(), batch_prepend_node(&params.prepend_text));
    prompt.insert("16".to_owned(), batch_concat_node("37"));
    prompt.insert("14".to_owned(), batch_save_text_node(&params.output_folder));
    prompt.insert(
        "13".to_owned(),
        batch_save_image_node(&params.output_folder),
    );
    prompt
}

/// 按 `[,，]` 切分并 trim、过滤空项（对齐 `handleApplyTags` 的 clean）。
pub fn split_tags(text: &str) -> Vec<String> {
    text.split([',', '，'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// 对齐 `appendPromptUpdater`：把 `text` 追加到 `current` 末尾（逗号+空格分隔）。
/// `dedupe=true` 时按 `[,，]` 切分、trim、忽略大小写去重；全部重复时返回 `None`（保持原值）。
pub fn append_prompt_text(current: &str, text: &str, dedupe: bool) -> Option<String> {
    let current = current.trim();
    let addition = if dedupe {
        let existing: HashSet<String> = current
            .split([',', '，'])
            .map(|part| part.trim().to_lowercase())
            .collect();
        let to_add: Vec<&str> = text
            .split([',', '，'])
            .map(str::trim)
            .filter(|part| !part.is_empty() && !existing.contains(&part.to_lowercase()))
            .collect();
        if to_add.is_empty() {
            return None;
        }
        to_add.join(", ")
    } else {
        text.to_owned()
    };
    Some(if current.is_empty() {
        addition
    } else {
        format!("{current}, {addition}")
    })
}

/// 解析 RFC3339 时间戳为毫秒（对齐 `new Date(iso).getTime()`）。
pub fn parse_iso_ms(iso: &str) -> Option<i64> {
    time::OffsetDateTime::parse(iso, &time::format_description::well_known::Rfc3339)
        .ok()
        .map(|dt| (dt.unix_timestamp_nanos() / 1_000_000) as i64)
}

/// 对齐 `MobileSyncFeed.timeAgo`。
pub fn time_ago(iso: &str, now_ms: i64) -> String {
    let Some(ms) = parse_iso_ms(iso) else {
        return "—".to_owned();
    };
    let seconds = ((now_ms - ms).max(0)) / 1000;
    if seconds < 60 {
        "刚刚".to_owned()
    } else if seconds < 3600 {
        format!("{} 分钟前", seconds / 60)
    } else if seconds < 86_400 {
        format!("{} 小时前", seconds / 3600)
    } else {
        format!("{} 天前", seconds / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_use_tagging() {
        let wd14 = Wd14Params::default();
        assert_eq!(wd14.image_name, "");
        assert_eq!(wd14.model, "wd-v1-4-moat-tagger-v2");
        assert_eq!(wd14.threshold, 0.35);
        assert_eq!(wd14.character_threshold, 0.85);
        assert!(wd14.replace_underscore);
        assert!(wd14.trailing_comma);
        assert_eq!(wd14.exclude_tags, "");
        assert_eq!(wd14.device, "GPU");

        let cl = ClSingleParams::default();
        assert_eq!(cl.model_name, "cl_tagger/cl_tagger_1_02.onnx");
        assert_eq!(cl.general, 0.55);
        assert_eq!(cl.character, 0.6);
        assert!(cl.replace_space);
        assert_eq!(
            cl.categories,
            "rating,artist,general,character,copyright,meta,model,quality"
        );
        assert_eq!(cl.session_method, "GPU");

        let cl_batch = ClBatchParams::default();
        assert_eq!(cl_batch.image_folder, r"F:\AI_lora\lora-data-img\tag-cs");
        assert_eq!(cl_batch.output_folder, "./ComfyUI-tag/cs");
        assert_eq!(cl_batch.prepend_text, "cs");
        assert_eq!(cl_batch.run_count, 20);
        assert_eq!(cl_batch.model_name, "cl_tagger/cl_tagger_1_02.onnx");

        let wd_batch = WdBatchParams::default();
        assert_eq!(wd_batch.image_folder, r"F:\AI_lora\lora-data-img\tag-cs");
        assert_eq!(wd_batch.output_folder, "./ComfyUI-tag/cs");
        assert_eq!(wd_batch.prepend_text, "cs");
        assert_eq!(wd_batch.run_count, 20);
        assert_eq!(wd_batch.model, "wd-v1-4-moat-tagger-v2");
        assert_eq!(wd_batch.threshold, 0.35);
        assert_eq!(wd_batch.character_threshold, 0.85);
        assert!(!wd_batch.replace_underscore);
        assert!(!wd_batch.trailing_comma);
        assert_eq!(wd_batch.device, "GPU");
    }

    #[test]
    fn params_roundtrip_camel_case() {
        let wd14 = Wd14Params::default();
        let value = serde_json::to_value(&wd14).unwrap();
        assert_eq!(value["imageName"], "");
        assert_eq!(value["characterThreshold"], 0.85);
        assert_eq!(value["replaceUnderscore"], true);
        assert_eq!(value["trailingComma"], true);
        assert_eq!(value["excludeTags"], "");
        let parsed: Wd14Params = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, wd14);

        let cl_batch = ClBatchParams::default();
        let value = serde_json::to_value(&cl_batch).unwrap();
        assert_eq!(value["imageFolder"], r"F:\AI_lora\lora-data-img\tag-cs");
        assert_eq!(value["prependText"], "cs");
        assert_eq!(value["runCount"], 20);
        assert_eq!(value["sessionMethod"], "GPU");
        let parsed: ClBatchParams = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, cl_batch);
    }

    #[test]
    fn wd14_prompt_matches_mobile_workflow() {
        let params = Wd14Params {
            image_name: "photo.png".to_owned(),
            ..Default::default()
        };
        let prompt = build_wd14_prompt(&params);
        let mut map = Map::new();
        for (key, value) in serde_json::to_value(&params).unwrap().as_object().unwrap() {
            map.insert(key.clone(), value.clone());
        }
        let expected = build_wd14_workflow(&map, "photo.png");
        assert_eq!(serde_json::to_value(&prompt).unwrap(), expected);
        assert_eq!(prompt["1"].class_type, "LoadImage");
        assert_eq!(prompt["1"].inputs["image"], "photo.png");
        assert_eq!(prompt["2"].class_type, "WD14Tagger|pysssss");
        assert_eq!(prompt["2"].inputs["image"], json!(["1", 0]));
        assert_eq!(prompt["2"].inputs["model"], "wd-v1-4-moat-tagger-v2");
        assert_eq!(prompt["2"].inputs["character_threshold"], 0.85);
        assert_eq!(prompt["2"].inputs["device"], "GPU");
        assert_eq!(prompt["3"].class_type, "PreviewImage");
        assert_eq!(prompt["4"].class_type, "> Save Text");
        assert_eq!(prompt["4"].inputs["folder"], "tagging");
        assert_eq!(prompt["4"].inputs["filename_opt"], "tag_temp");
    }

    #[test]
    fn wd14_prompt_omits_empty_device() {
        let params = Wd14Params {
            image_name: "a.png".to_owned(),
            device: String::new(),
            ..Default::default()
        };
        let prompt = build_wd14_prompt(&params);
        assert!(!prompt["2"].inputs.contains_key("device"));
    }

    #[test]
    fn cl_single_prompt_matches_builder() {
        let params = ClSingleParams {
            image_name: "cl.png".to_owned(),
            ..Default::default()
        };
        let prompt = build_cl_single_prompt(&params);
        assert_eq!(prompt.len(), 4);
        assert_eq!(prompt["1"].class_type, "LoadImage");
        assert_eq!(prompt["1"].inputs["image"], "cl.png");
        assert_eq!(prompt["2"].class_type, "cl_tagger_mira");
        assert_eq!(prompt["2"].inputs["image"], json!(["1", 0]));
        assert_eq!(
            prompt["2"].inputs["model_name"],
            "cl_tagger/cl_tagger_1_02.onnx"
        );
        assert_eq!(prompt["2"].inputs["general"], 0.55);
        assert_eq!(prompt["2"].inputs["character"], 0.6);
        assert_eq!(prompt["2"].inputs["replace_space"], true);
        assert_eq!(prompt["2"].inputs["session_method"], "GPU");
        assert_eq!(prompt["3"].class_type, "PreviewImage");
        assert_eq!(prompt["4"].class_type, "> Save Text");
        assert_eq!(prompt["4"].inputs["text"], json!(["2", 0]));
    }

    #[test]
    fn cl_batch_prompt_matches_builder() {
        let params = ClBatchParams::default();
        let prompt = build_cl_batch_prompt(&params, 3);
        assert_eq!(prompt.len(), 6);
        assert_eq!(prompt["15"].class_type, "> Load Image From Folder");
        assert_eq!(prompt["15"].inputs["index"], 3);
        assert_eq!(prompt["15"].inputs["image_folder"], params.image_folder);
        assert_eq!(prompt["1"].class_type, "cl_tagger_mira");
        assert_eq!(prompt["1"].inputs["image"], json!(["15", 0]));
        assert_eq!(prompt["19"].class_type, "> Text");
        assert_eq!(prompt["19"].inputs["text"], "cs");
        assert_eq!(prompt["16"].class_type, "Text Concatenate");
        assert_eq!(prompt["16"].inputs["text_a"], json!(["19", 0]));
        assert_eq!(prompt["16"].inputs["text_b"], json!(["1", 0]));
        assert_eq!(prompt["16"].inputs["delimiter"], ", ");
        assert_eq!(prompt["16"].inputs["clean_whitespace"], "false");
        assert_eq!(prompt["14"].class_type, "> Save Text");
        assert_eq!(prompt["14"].inputs["text"], json!(["16", 0]));
        assert_eq!(prompt["14"].inputs["filename_opt"], json!(["15", 1]));
        assert_eq!(prompt["14"].inputs["filename_prefix"], "_");
        assert_eq!(prompt["14"].inputs["folder"], "./ComfyUI-tag/cs");
        assert_eq!(prompt["13"].class_type, "> Save Image");
        assert_eq!(prompt["13"].inputs["images"], json!(["15", 0]));
        assert_eq!(prompt["13"].inputs["overwrite_warning"], false);
        assert_eq!(prompt["13"].inputs["include_metadata"], true);
        assert_eq!(prompt["13"].inputs["extension"], "png");
        assert_eq!(prompt["13"].inputs["quality"], 95);
    }

    #[test]
    fn wd_batch_prompt_matches_builder() {
        let params = WdBatchParams::default();
        let prompt = build_wd_batch_prompt(&params, 0);
        assert_eq!(prompt.len(), 6);
        assert_eq!(prompt["15"].class_type, "> Load Image From Folder");
        assert_eq!(prompt["37"].class_type, "WD14Tagger|pysssss");
        assert_eq!(prompt["37"].inputs["image"], json!(["15", 0]));
        assert_eq!(prompt["37"].inputs["model"], "wd-v1-4-moat-tagger-v2");
        assert_eq!(prompt["37"].inputs["threshold"], 0.35);
        assert_eq!(prompt["37"].inputs["character_threshold"], 0.85);
        assert_eq!(prompt["37"].inputs["replace_underscore"], false);
        assert_eq!(prompt["37"].inputs["trailing_comma"], false);
        assert_eq!(prompt["37"].inputs["device"], "GPU");
        assert_eq!(prompt["16"].inputs["text_b"], json!(["37", 0]));
        assert_eq!(prompt["14"].inputs["folder"], "./ComfyUI-tag/cs");
        assert_eq!(prompt["13"].inputs["folder"], "./ComfyUI-tag/cs");
    }

    #[test]
    fn append_prompt_text_dedupes_case_insensitively() {
        assert_eq!(
            append_prompt_text("1girl, solo", "solo, 1GIRL, smile", true),
            Some("1girl, solo, smile".to_owned())
        );
        assert_eq!(
            append_prompt_text("", "a, b", true),
            Some("a, b".to_owned())
        );
        assert_eq!(append_prompt_text("a, b", "A，B", true), None);
        assert_eq!(
            append_prompt_text("a，b", "c，d", true),
            Some("a，b, c, d".to_owned())
        );
        assert_eq!(append_prompt_text("x", "y", false), Some("x, y".to_owned()));
        assert_eq!(append_prompt_text("  ", "y", false), Some("y".to_owned()));
    }

    #[test]
    fn split_tags_handles_both_commas() {
        assert_eq!(
            split_tags(" 1girl, solo，smile ,, "),
            vec!["1girl".to_owned(), "solo".to_owned(), "smile".to_owned()]
        );
        assert!(split_tags(" , ， ").is_empty());
    }

    #[test]
    fn time_ago_matches_feed_labels() {
        let now = 1_760_000_000_000_i64;
        let iso = |ms: i64| {
            let secs = ms / 1000;
            let days = secs.div_euclid(86_400);
            let rem = secs.rem_euclid(86_400);
            let (y, m, d) = civil(days);
            format!(
                "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z",
                rem / 3600,
                (rem % 3600) / 60,
                rem % 60
            )
        };
        fn civil(days: i64) -> (i64, i64, i64) {
            let z = days + 719_468;
            let era = z.div_euclid(146_097);
            let doe = z - era * 146_097;
            let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
            let y = yoe + era * 400;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            (if m <= 2 { y + 1 } else { y }, m, d)
        }
        assert_eq!(time_ago(&iso(now - 5_000), now), "刚刚");
        assert_eq!(time_ago(&iso(now - 120_000), now), "2 分钟前");
        assert_eq!(time_ago(&iso(now - 7_200_000), now), "2 小时前");
        assert_eq!(time_ago(&iso(now - 172_800_000), now), "2 天前");
        assert_eq!(time_ago("not-a-date", now), "—");
        assert_eq!(time_ago(&iso(now + 60_000), now), "刚刚");
    }
}
