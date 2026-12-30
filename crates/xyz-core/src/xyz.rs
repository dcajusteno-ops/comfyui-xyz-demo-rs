//! XYZ 控制器领域模型（S2.10，对齐 `lib/xyz.ts` + `useXyz.ts` + `XyzController.tsx` 的轴/预设/组合逻辑）。
//!
//! 轴值解析、笛卡尔组合、patch 合并与回填全部在 `serde_json::Value` 上操作，
//! 与前端 `Partial<BaseGenerationParams>` 的任意键语义一致（含 `stages`/`hires`/`refine`/`img2img` 按层合并）。

use std::collections::{BTreeMap, HashSet};

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::anima::{AnimaGenerationParams, ANIMA_STAGE_META};
use crate::multi::MultiGenerationParams;
use crate::resolution::ResolutionParams;
use crate::workflow::{
    build_anima_prompt, build_default_prompt, build_highres_prompt, build_multi_prompt, AnimaCaps,
    BaseGenerationParams, ComfyPrompt, HighresParams,
};

pub const XYZ_TARGETS: [(&str, &str); 4] = [
    ("default", "默认生图"),
    ("multi", "多人工作流"),
    ("highres", "高清修复"),
    ("anima", "Anima 生图"),
];

pub fn template_label(target: &str) -> &'static str {
    XYZ_TARGETS
        .iter()
        .find(|(id, _)| *id == target)
        .map(|(_, label)| *label)
        .unwrap_or("默认生图")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XyzAxis {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_field")]
    pub field: String,
    #[serde(default)]
    pub values: String,
}

fn default_field() -> String {
    "seed".to_owned()
}

impl XyzAxis {
    pub fn new(enabled: bool, field: &str, values: &str) -> Self {
        Self {
            enabled,
            field: field.to_owned(),
            values: values.to_owned(),
        }
    }
}

pub fn default_xyz_axes() -> Vec<XyzAxis> {
    vec![
        XyzAxis::new(true, "seed", "1,2"),
        XyzAxis::new(false, "cfg", "5,7"),
        XyzAxis::new(false, "steps", "20..30..10"),
    ]
}

#[derive(Debug, Clone, PartialEq)]
pub enum XyzValue {
    Text(String),
    Number(f64),
}

impl XyzValue {
    pub fn as_string(&self) -> String {
        match self {
            XyzValue::Text(text) => text.clone(),
            XyzValue::Number(number) => format_number(*number),
        }
    }
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn round_axis_number(value: f64) -> f64 {
    (value * 100000.0).round() / 100000.0
}

const NUMERIC_FIELDS: [&str; 25] = [
    "seed",
    "steps",
    "cfg",
    "width",
    "height",
    "resolutionMegapixels",
    "denoise",
    "animaHiresPrePercent",
    "animaHiresPostPercent",
    "animaRefineSteps",
    "animaRefineCfg",
    "animaRefineDenoise",
    "drawTextSize",
    "drawTextWidth",
    "drawTextHeight",
    "drawTextMaxWidth",
    "drawTextLineSpacing",
    "drawTextLetterSpacing",
    "drawTextGlowBlur",
    "drawTextShadowDistance",
    "drawTextShadowBlur",
    "drawTextOffsetX",
    "drawTextOffsetY",
    "drawTextRotation",
    "drawTextStrokeWidth",
];

pub fn is_numeric_field(field: &str) -> bool {
    if field.starts_with("loraStrength_") || field.starts_with("loraAppendStrength_") {
        return true;
    }
    if field.starts_with("loraName_") || field.starts_with("loraAppendName_") {
        return false;
    }
    NUMERIC_FIELDS.contains(&field)
}

pub fn is_library_model_field(field: &str) -> bool {
    field.starts_with("loraName_") || field.starts_with("loraAppendName_")
}

pub fn is_boolean_field(field: &str) -> bool {
    field == "drawTextSyncWithImage" || field.starts_with("animaStage_")
}

pub fn axis_value_placeholder(field: &str) -> Option<&'static str> {
    if is_library_model_field(field) {
        return Some("模型名{1..4}、模型名*、1..6 或文件名");
    }
    if field == "resolutionAspect" {
        return Some("2:3 (Portrait Photo), 3:4 (Portrait Standard)");
    }
    if is_numeric_field(field) {
        return Some("0.3, 0.5, 0.4..1.0 或 0.4..1.0..0.2");
    }
    None
}

fn wildcard_to_regexp(pattern: &str) -> Option<regex::Regex> {
    let mut escaped = String::with_capacity(pattern.len() * 2);
    for ch in pattern.chars() {
        match ch {
            '.' | '+' | '^' | '$' | '{' | '}' | '(' | ')' | '|' | '[' | ']' | '\\' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            '*' => escaped.push_str(".*"),
            '?' => escaped.push('.'),
            other => escaped.push(other),
        }
    }
    regex::RegexBuilder::new(&format!("^{escaped}$"))
        .case_insensitive(true)
        .build()
        .ok()
}

fn strip_safetensors(name: &str) -> &str {
    if name.len() >= ".safetensors".len()
        && name[name.len() - ".safetensors".len()..].eq_ignore_ascii_case(".safetensors")
    {
        &name[..name.len() - ".safetensors".len()]
    } else {
        name
    }
}

fn expand_numeric_range_token(value: &str) -> Option<Vec<f64>> {
    let segments: Vec<&str> = value.split("..").collect();
    if segments.len() < 2 || segments.len() > 3 {
        return None;
    }
    if segments.iter().any(|part| part.trim().is_empty()) {
        return None;
    }
    let mut numbers = Vec::with_capacity(segments.len());
    for part in &segments {
        let parsed = part.trim().parse::<f64>().ok()?;
        if !parsed.is_finite() {
            return None;
        }
        numbers.push(parsed);
    }
    let start = numbers[0];
    let end = numbers[1];
    let default_step = if start.fract() == 0.0 && end.fract() == 0.0 {
        1.0
    } else {
        0.1
    };
    let step = if segments.len() == 3 {
        numbers[2]
    } else {
        default_step
    };
    if !step.is_finite() || step == 0.0 {
        return None;
    }
    let mut values = Vec::new();
    let direction = if start <= end { 1.0 } else { -1.0 };
    let actual_step = step.abs() * direction;
    let mut current = start;
    for _ in 0..=256 {
        let in_range = if direction > 0.0 {
            current <= end
        } else {
            current >= end
        };
        if !in_range {
            break;
        }
        values.push(round_axis_number(current));
        if values.len() > 256 {
            break;
        }
        current += actual_step;
    }
    Some(values)
}

fn parse_brace_expansion(value: &str) -> Option<Vec<String>> {
    let re = regex::Regex::new(r"^(.*)\{(\d+)\.\.(\d+)(?:\.\.(\d+))?\}(.*)$").ok()?;
    let caps = re.captures(value)?;
    let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("");
    let start_str = caps.get(2)?.as_str();
    let end_str = caps.get(3)?.as_str();
    let step_str = caps.get(4).map(|m| m.as_str());
    let suffix = caps.get(5).map(|m| m.as_str()).unwrap_or("");
    let start: i64 = start_str.parse().ok()?;
    let end: i64 = end_str.parse().ok()?;
    let step: i64 = step_str.and_then(|s| s.parse().ok()).unwrap_or(1);
    if step <= 0 {
        return None;
    }
    let pad_len = if start_str.len() == end_str.len() && start_str.starts_with('0') {
        start_str.len()
    } else {
        0
    };
    let mut expanded = Vec::new();
    let direction: i64 = if start <= end { 1 } else { -1 };
    let actual_step = step * direction;
    let mut i = start;
    for _ in 0..=256 {
        let in_range = if direction > 0 { i <= end } else { i >= end };
        if !in_range {
            break;
        }
        let digits = if pad_len > 0 {
            format!("{:0width$}", i, width = pad_len)
        } else {
            i.to_string()
        };
        expanded.push(format!("{prefix}{digits}{suffix}"));
        if expanded.len() > 256 {
            break;
        }
        i += actual_step;
    }
    Some(expanded)
}

fn parse_library_range(value: &str) -> Option<(i64, i64, i64)> {
    let re = regex::Regex::new(r"^(\d+)\s*\.\.\s*(\d+)(?:\s*\.\.\s*(\d+))?$").ok()?;
    let caps = re.captures(value)?;
    let start: i64 = caps.get(1)?.as_str().parse().ok()?;
    let end: i64 = caps.get(2)?.as_str().parse().ok()?;
    let step: i64 = caps
        .get(3)
        .and_then(|m| m.as_str().parse().ok())
        .unwrap_or(1);
    if step <= 0 {
        return None;
    }
    Some((start, end, step))
}

pub fn parse_axis_values(raw: &str, field: &str, library: Option<&[String]>) -> Vec<XyzValue> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let lib = library.filter(|names| !names.is_empty() && is_library_model_field(field));
    let mut expanded: Vec<XyzValue> = Vec::new();
    for token in trimmed.split([',', '\n']) {
        let value = token.trim();
        if value.is_empty() {
            continue;
        }
        if is_numeric_field(field) {
            if let Some(numbers) = expand_numeric_range_token(value) {
                expanded.extend(numbers.into_iter().map(XyzValue::Number));
                continue;
            }
        }
        if let Some(lib) = lib {
            if value == "*" || value.eq_ignore_ascii_case("all") {
                expanded.extend(lib.iter().take(256).cloned().map(XyzValue::Text));
                continue;
            }
            if value.contains('*') || value.contains('?') {
                if let Some(pattern) = wildcard_to_regexp(value) {
                    let matched: Vec<XyzValue> = lib
                        .iter()
                        .filter(|name| {
                            pattern.is_match(name) || pattern.is_match(strip_safetensors(name))
                        })
                        .take(256)
                        .cloned()
                        .map(XyzValue::Text)
                        .collect();
                    expanded.extend(matched);
                    continue;
                }
            }
            if let Some((start, end, step)) = parse_library_range(value) {
                let direction: i64 = if start <= end { 1 } else { -1 };
                let mut i = start;
                let mut count = 0;
                while if direction > 0 { i <= end } else { i >= end } {
                    if i >= 1 && (i as usize) <= lib.len() {
                        expanded.push(XyzValue::Text(lib[(i - 1) as usize].clone()));
                    }
                    count += 1;
                    if count > 256 {
                        break;
                    }
                    i += step * direction;
                }
                continue;
            }
        }
        if let Some(items) = parse_brace_expansion(value) {
            expanded.extend(items.into_iter().map(XyzValue::Text));
            continue;
        }
        expanded.push(XyzValue::Text(value.to_owned()));
    }

    let mut out: Vec<XyzValue> = Vec::new();
    for value in expanded {
        let mapped = match value {
            XyzValue::Text(text) => {
                if let Some(lib) = lib {
                    if !text.is_empty() && text.chars().all(|c| c.is_ascii_digit()) {
                        match text.parse::<usize>() {
                            Ok(index) if index >= 1 && index <= lib.len() => {
                                Some(XyzValue::Text(lib[index - 1].clone()))
                            }
                            _ => None,
                        }
                    } else if is_numeric_field(field) {
                        match text.parse::<f64>() {
                            Ok(number) if number.is_finite() => Some(XyzValue::Number(number)),
                            _ => Some(XyzValue::Text(text)),
                        }
                    } else {
                        Some(XyzValue::Text(text))
                    }
                } else if is_numeric_field(field) {
                    match text.parse::<f64>() {
                        Ok(number) if number.is_finite() => Some(XyzValue::Number(number)),
                        _ => Some(XyzValue::Text(text)),
                    }
                } else {
                    Some(XyzValue::Text(text))
                }
            }
            number => Some(number),
        };
        if let Some(value) = mapped {
            out.push(value);
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct XyzCombination {
    pub label: String,
    pub patch: Map<String, Value>,
    pub original_index: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XyzLoraRef {
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

const NESTED_PATCH_KEYS: [&str; 5] = ["stages", "hires", "refine", "img2img", "resolution"];

const TRUTHY_AXIS_VALUES: [&str; 6] = ["true", "1", "on", "yes", "开", "是"];

fn number_value(number: f64) -> Value {
    if !number.is_finite() {
        return Value::Null;
    }
    if number.fract() == 0.0 && number.abs() < 9e15 {
        return Value::from(number as i64);
    }
    serde_json::Number::from_f64(number)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

fn parse_value(field: &str, value: &XyzValue) -> Value {
    if is_numeric_field(field) {
        return match value {
            XyzValue::Number(number) => number_value(*number),
            XyzValue::Text(text) => match text.parse::<f64>() {
                Ok(number) if number.is_finite() => number_value(number),
                _ => Value::Null,
            },
        };
    }
    if is_boolean_field(field) {
        let text = value.as_string().to_lowercase();
        let truthy = TRUTHY_AXIS_VALUES.contains(&text.as_str())
            || matches!(value, XyzValue::Number(number) if *number == 1.0);
        return Value::Bool(truthy);
    }
    Value::String(value.as_string())
}

fn lora_placeholder(name: &str, value: &XyzValue, with_patch_name: bool) -> Value {
    let mut entry = Map::new();
    entry.insert("name".to_owned(), Value::String(name.to_owned()));
    entry.insert("active".to_owned(), Value::Bool(true));
    if with_patch_name {
        entry.insert("strength".to_owned(), number_value(0.0));
        entry.insert("clipStrength".to_owned(), number_value(0.0));
        entry.insert("patchName".to_owned(), Value::String(value.as_string()));
    } else {
        let number = match value {
            XyzValue::Number(n) => *n,
            XyzValue::Text(text) => text.parse::<f64>().unwrap_or(0.0),
        };
        entry.insert("strength".to_owned(), number_value(number));
        entry.insert("clipStrength".to_owned(), number_value(number));
    }
    Value::Array(vec![Value::Object(entry)])
}

fn field_patch(field: &str, value: &XyzValue) -> Map<String, Value> {
    let mut patch = Map::new();
    if field == "positiveAppend" {
        let text = value.as_string();
        patch.insert("positivePrompt".to_owned(), Value::String(text.clone()));
        patch.insert("filenameSuffix".to_owned(), Value::String(text));
        return patch;
    }
    if let Some(rest) = field.strip_prefix("loraStrength_") {
        let idx = rest.parse::<i64>().unwrap_or(0);
        patch.insert(
            "loras".to_owned(),
            lora_placeholder(&format!("__LORA_STRENGTH_{idx}__"), value, false),
        );
        return patch;
    }
    if let Some(rest) = field.strip_prefix("loraName_") {
        let idx = rest.parse::<i64>().unwrap_or(0);
        patch.insert(
            "loras".to_owned(),
            lora_placeholder(&format!("__LORA_NAME_{idx}__"), value, true),
        );
        return patch;
    }
    if let Some(rest) = field.strip_prefix("loraAppendName_") {
        let idx = rest.parse::<i64>().unwrap_or(0);
        patch.insert(
            "loras".to_owned(),
            lora_placeholder(&format!("__LORA_APPEND_NAME_{idx}__"), value, true),
        );
        return patch;
    }
    if let Some(rest) = field.strip_prefix("loraAppendStrength_") {
        let idx = rest.parse::<i64>().unwrap_or(0);
        patch.insert(
            "loras".to_owned(),
            lora_placeholder(&format!("__LORA_APPEND_STRENGTH_{idx}__"), value, false),
        );
        return patch;
    }
    let nested = |key: &str, sub: &str, value: Value| -> Map<String, Value> {
        let mut inner = Map::new();
        inner.insert(sub.to_owned(), value);
        let mut outer = Map::new();
        outer.insert(key.to_owned(), Value::Object(inner));
        outer
    };
    match field {
        "animaHiresPrePercent" => return nested("hires", "prePercent", parse_value(field, value)),
        "animaHiresPostPercent" => {
            return nested("hires", "postPercent", parse_value(field, value))
        }
        "animaRefineSteps" => return nested("refine", "steps", parse_value(field, value)),
        "animaRefineCfg" => return nested("refine", "cfg", parse_value(field, value)),
        "animaRefineDenoise" => return nested("refine", "denoise", parse_value(field, value)),
        "resolutionAspect" => {
            return nested(
                "resolution",
                "aspectRatio",
                Value::String(value.as_string()),
            )
        }
        "resolutionMegapixels" => {
            return nested("resolution", "megapixels", parse_value(field, value))
        }
        "drawTextText" => {
            let mut inner = Map::new();
            inner.insert("text".to_owned(), Value::String(value.as_string()));
            inner.insert("enabled".to_owned(), Value::Bool(true));
            patch.insert("drawText".to_owned(), Value::Object(inner));
            return patch;
        }
        "drawTextFont" => {
            let mut inner = Map::new();
            inner.insert("font".to_owned(), Value::String(value.as_string()));
            inner.insert("enabled".to_owned(), Value::Bool(true));
            patch.insert("drawText".to_owned(), Value::Object(inner));
            return patch;
        }
        _ => {}
    }
    if let Some(stage_key) = field.strip_prefix("animaStage_") {
        return nested("stages", stage_key, parse_value(field, value));
    }
    if field.starts_with("drawText") && field.len() > 8 {
        let sub = &field[8..];
        let mut chars = sub.chars();
        let camel = match chars.next() {
            Some(first) => first.to_lowercase().collect::<String>() + chars.as_str(),
            None => String::new(),
        };
        let mut inner = Map::new();
        inner.insert(camel, parse_value(field, value));
        inner.insert("enabled".to_owned(), Value::Bool(true));
        patch.insert("drawText".to_owned(), Value::Object(inner));
        return patch;
    }
    patch.insert(field.to_owned(), parse_value(field, value));
    patch
}

fn merge_nested(target: &mut Map<String, Value>, key: &str, value: &Value) {
    let (Some(Value::Object(current)), Value::Object(incoming)) = (target.get(key), value) else {
        return;
    };
    let mut merged = current.clone();
    for (k, v) in incoming {
        merged.insert(k.clone(), v.clone());
    }
    target.insert(key.to_owned(), Value::Object(merged));
}

fn merge_patch(patch: &Map<String, Value>, fp: &Map<String, Value>) -> Map<String, Value> {
    let mut next = patch.clone();
    for (key, value) in fp {
        if NESTED_PATCH_KEYS.contains(&key.as_str()) {
            if let (Some(Value::Object(current)), Value::Object(incoming)) = (next.get(key), value)
            {
                let mut merged = current.clone();
                for (k, v) in incoming {
                    merged.insert(k.clone(), v.clone());
                }
                next.insert(key.clone(), Value::Object(merged));
                continue;
            }
        }
        next.insert(key.clone(), value.clone());
    }
    if let (Some(Value::Array(a)), Some(Value::Array(b))) = (patch.get("loras"), fp.get("loras")) {
        let mut merged = a.clone();
        merged.extend(b.iter().cloned());
        next.insert("loras".to_owned(), Value::Array(merged));
    }
    if let (Some(Value::Object(a)), Some(Value::Object(b))) =
        (patch.get("drawText"), fp.get("drawText"))
    {
        let mut merged = a.clone();
        for (k, v) in b {
            merged.insert(k.clone(), v.clone());
        }
        next.insert("drawText".to_owned(), Value::Object(merged));
    }
    for key in NESTED_PATCH_KEYS {
        if let Some(value) = fp.get(key) {
            merge_nested(&mut next, key, value);
        }
    }
    next
}

pub fn build_xyz_combinations(
    axes: &[XyzAxis],
    loras_of_target: &[XyzLoraRef],
    excluded: Option<&HashSet<usize>>,
    library: &[String],
) -> Vec<XyzCombination> {
    let active: Vec<(&XyzAxis, Vec<XyzValue>)> = axes
        .iter()
        .filter(|axis| axis.enabled)
        .map(|axis| {
            (
                axis,
                parse_axis_values(
                    &axis.values,
                    &axis.field,
                    if library.is_empty() {
                        None
                    } else {
                        Some(library)
                    },
                ),
            )
        })
        .filter(|(_, values)| !values.is_empty())
        .collect();
    if active.is_empty() {
        return Vec::new();
    }
    let mut combinations = Vec::new();
    let mut current_index = 0usize;
    walk_combinations(
        &active,
        0,
        &Map::new(),
        &[],
        loras_of_target,
        excluded,
        &mut current_index,
        &mut combinations,
    );
    combinations
}

#[allow(clippy::too_many_arguments)]
fn walk_combinations(
    active: &[(&XyzAxis, Vec<XyzValue>)],
    index: usize,
    patch: &Map<String, Value>,
    labels: &[String],
    loras: &[XyzLoraRef],
    excluded: Option<&HashSet<usize>>,
    current_index: &mut usize,
    out: &mut Vec<XyzCombination>,
) {
    if index == active.len() {
        let skip = excluded.is_some_and(|set| set.contains(current_index));
        if !skip {
            out.push(XyzCombination {
                label: labels.join(" / "),
                patch: patch.clone(),
                original_index: *current_index,
            });
        }
        *current_index += 1;
        return;
    }
    let (axis, values) = &active[index];
    for value in values {
        let fp = field_patch(&axis.field, value);
        let next_patch = merge_patch(patch, &fp);
        let mut next_labels = labels.to_vec();
        next_labels.push(format!(
            "{}={}",
            field_label(&axis.field, loras),
            value.as_string()
        ));
        walk_combinations(
            active,
            index + 1,
            &next_patch,
            &next_labels,
            loras,
            excluded,
            current_index,
            out,
        );
    }
}

fn append_positive_prompt(params: &Value, append: &str) -> Value {
    let current = params
        .get("positivePrompt")
        .and_then(Value::as_str)
        .unwrap_or("");
    let joined: Vec<&str> = [current.trim(), append.trim()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    Value::String(joined.join("\n"))
}

/// 对齐 `applyXyzPatch`：扁平键整体覆盖，`positivePrompt` 追加，`loras`/`drawText` 合并，
/// 嵌套层（`stages`/`hires`/`refine`/`img2img`）仅在目标参数本身存在该层时按层合并。
pub fn apply_xyz_patch(params: &Value, patch: &Map<String, Value>) -> Value {
    let mut flat = patch.clone();
    let mut nested: BTreeMap<String, Value> = BTreeMap::new();
    for key in NESTED_PATCH_KEYS {
        if let Some(value) = flat.remove(key) {
            if value.is_object() {
                nested.insert(key.to_owned(), value);
            }
        }
    }
    let mut next = params.as_object().cloned().unwrap_or_default();
    for (key, value) in &flat {
        next.insert(key.clone(), value.clone());
    }
    if let Some(Value::String(append)) = patch.get("positivePrompt") {
        if !append.is_empty() {
            next.insert(
                "positivePrompt".to_owned(),
                append_positive_prompt(params, append),
            );
        }
    }
    if let Some(loras) = patch.get("loras") {
        next.insert("loras".to_owned(), loras.clone());
    }
    if let Some(draw_text) = patch.get("drawText") {
        let merged = match (params.get("drawText"), draw_text) {
            (Some(Value::Object(current)), Value::Object(incoming)) => {
                let mut merged = current.clone();
                for (k, v) in incoming {
                    merged.insert(k.clone(), v.clone());
                }
                Value::Object(merged)
            }
            _ => draw_text.clone(),
        };
        next.insert("drawText".to_owned(), merged);
    }
    if (flat.contains_key("width") || flat.contains_key("height"))
        && !nested.contains_key("resolution")
    {
        next.remove("resolution");
    }
    for (key, value) in &nested {
        if key == "resolution" {
            let existing = match params.get("resolution") {
                Some(Value::Object(current)) => Some(current.clone()),
                _ => params
                    .get("width")
                    .and_then(Value::as_i64)
                    .zip(params.get("height").and_then(Value::as_i64))
                    .and_then(|(width, height)| {
                        serde_json::to_value(ResolutionParams::from_legacy_size(width, height))
                            .ok()
                            .and_then(|value| value.as_object().cloned())
                    }),
            };
            let merged = match (existing, value) {
                (Some(mut current), Value::Object(incoming)) => {
                    for (k, v) in incoming {
                        current.insert(k.clone(), v.clone());
                    }
                    Value::Object(current)
                }
                _ => value.clone(),
            };
            next.insert(key.clone(), merged);
        } else if params.get(key).is_some_and(Value::is_object) {
            merge_nested(&mut next, key, value);
        }
    }
    if let Some(resolution_value) = next.get("resolution").cloned() {
        if let Ok(mut resolution) = serde_json::from_value::<ResolutionParams>(resolution_value) {
            resolution.normalize();
            let (width, height) = resolution.size();
            next.insert("width".to_owned(), Value::from(width));
            next.insert("height".to_owned(), Value::from(height));
            if let Ok(value) = serde_json::to_value(&resolution) {
                next.insert("resolution".to_owned(), value);
            }
        }
    }
    Value::Object(next)
}

fn first_digits(name: &str) -> usize {
    let digits: String = name.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse::<usize>().unwrap_or(0)
}

fn lora_strength_patch(params: &mut Value, index: usize, strength: f64) {
    let Some(loras) = params.get_mut("loras").and_then(Value::as_array_mut) else {
        return;
    };
    if index >= loras.len() {
        return;
    }
    if let Some(entry) = loras[index].as_object_mut() {
        entry.insert("strength".to_owned(), Value::from(strength));
        entry.insert("clipStrength".to_owned(), Value::from(strength));
    }
}

fn lora_name_patch(params: &mut Value, index: usize, name: &str) {
    let Some(loras) = params.get_mut("loras").and_then(Value::as_array_mut) else {
        return;
    };
    if index >= loras.len() {
        return;
    }
    if let Some(entry) = loras[index].as_object_mut() {
        entry.insert("name".to_owned(), Value::String(name.to_owned()));
    }
}

/// 对齐 `applySpecialXyzPatch`：先拆出 LoRA 占位项，再应用普通 patch，最后回填强度/名称/追加 LoRA。
pub fn apply_special_xyz_patch<T>(params: &T, combo: &XyzCombination) -> T
where
    T: Serialize + DeserializeOwned + Clone,
{
    let Ok(value) = serde_json::to_value(params) else {
        return params.clone();
    };
    let mut patch = combo.patch.clone();
    let loras = patch
        .remove("loras")
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let mut strength_loras: Vec<(usize, f64)> = Vec::new();
    let mut name_loras: Vec<(usize, String)> = Vec::new();
    let mut append_names: Vec<(usize, String)> = Vec::new();
    let mut append_strengths: Vec<(usize, f64)> = Vec::new();
    for lora in &loras {
        let Some(name) = lora.get("name").and_then(Value::as_str) else {
            continue;
        };
        if name.starts_with("__LORA_STRENGTH_") {
            strength_loras.push((
                first_digits(name),
                lora.get("strength").and_then(Value::as_f64).unwrap_or(0.0),
            ));
        } else if name.starts_with("__LORA_NAME_") {
            name_loras.push((
                first_digits(name),
                lora.get("patchName")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            ));
        } else if name.starts_with("__LORA_APPEND_NAME_") {
            append_names.push((
                first_digits(name),
                lora.get("patchName")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            ));
        } else if name.starts_with("__LORA_APPEND_STRENGTH_") {
            append_strengths.push((
                first_digits(name),
                lora.get("strength").and_then(Value::as_f64).unwrap_or(0.0),
            ));
        }
    }
    let mut next = apply_xyz_patch(&value, &patch);
    for (index, strength) in strength_loras {
        lora_strength_patch(&mut next, index, strength);
    }
    for (index, name) in name_loras {
        lora_name_patch(&mut next, index, &name);
    }
    let mut appended: BTreeMap<usize, (String, f64)> = BTreeMap::new();
    for (index, name) in append_names {
        appended.insert(index, (name, 1.0));
    }
    for (index, strength) in append_strengths {
        let entry = appended
            .entry(index)
            .or_insert_with(|| (String::new(), 1.0));
        entry.1 = strength;
    }
    let to_append: Vec<Value> = appended
        .into_values()
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, strength)| {
            let mut entry = Map::new();
            entry.insert("name".to_owned(), Value::String(name));
            entry.insert("strength".to_owned(), Value::from(strength));
            entry.insert("clipStrength".to_owned(), Value::from(strength));
            entry.insert("active".to_owned(), Value::Bool(true));
            Value::Object(entry)
        })
        .collect();
    if !to_append.is_empty() {
        let mut loras = next
            .get("loras")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        loras.extend(to_append);
        if let Some(obj) = next.as_object_mut() {
            obj.insert("loras".to_owned(), Value::Array(loras));
        }
    }
    serde_json::from_value(next).unwrap_or_else(|_| params.clone())
}

pub fn field_label(field: &str, loras: &[XyzLoraRef]) -> String {
    if let Some(rest) = field.strip_prefix("loraStrength_") {
        let idx = rest.parse::<usize>().unwrap_or(0);
        return match loras.get(idx) {
            Some(lora) => format!(
                "{} 强度",
                lora.display_name
                    .clone()
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| lora.name.clone())
            ),
            None => format!("LoRA {} 强度", idx + 1),
        };
    }
    if let Some(rest) = field.strip_prefix("loraName_") {
        let idx = rest.parse::<usize>().unwrap_or(0);
        return match loras.get(idx) {
            Some(lora) => format!(
                "替换 {} 模型",
                lora.display_name
                    .clone()
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| lora.name.clone())
            ),
            None => format!("LoRA {} 模型", idx + 1),
        };
    }
    if let Some(rest) = field.strip_prefix("loraAppendName_") {
        let idx = rest.parse::<usize>().unwrap_or(0);
        return format!("追加 LoRA {idx} 模型");
    }
    if let Some(rest) = field.strip_prefix("loraAppendStrength_") {
        let idx = rest.parse::<usize>().unwrap_or(0);
        return format!("追加 LoRA {idx} 强度");
    }
    if let Some(stage_key) = field.strip_prefix("animaStage_") {
        let label = ANIMA_STAGE_META
            .iter()
            .find(|(key, _)| *key == stage_key)
            .map(|(_, label)| *label)
            .unwrap_or(stage_key);
        return format!("阶段：{label}");
    }
    let label = match field {
        "seed" => "Seed",
        "steps" => "Steps",
        "cfg" => "CFG",
        "width" => "宽",
        "height" => "高",
        "resolutionAspect" => "宽高比",
        "resolutionMegapixels" => "百万像素",
        "samplerName" => "采样器",
        "scheduler" => "调度器",
        "denoise" => "重绘",
        "positiveAppend" => "正向追加",
        "animaHiresPrePercent" => "放大①百分比",
        "animaHiresPostPercent" => "放大②百分比",
        "animaRefineSteps" => "精修步数",
        "animaRefineCfg" => "精修 CFG",
        "animaRefineDenoise" => "精修重绘",
        "drawTextText" => "文字内容",
        "drawTextFont" => "文字字体",
        "drawTextSize" => "文字大小",
        "drawTextColor" => "文字颜色",
        "drawTextWidth" => "画布宽",
        "drawTextHeight" => "画布高",
        "drawTextMaxWidth" => "文字换行宽",
        "drawTextLineSpacing" => "行间距",
        "drawTextLetterSpacing" => "字间距",
        "drawTextGlowBlur" => "发光模糊",
        "drawTextGlowColor" => "发光颜色",
        "drawTextShadowDistance" => "阴影距离",
        "drawTextShadowBlur" => "阴影模糊",
        "drawTextShadowColor" => "阴影颜色",
        "drawTextHorizontalAlign" => "水平对齐",
        "drawTextVerticalAlign" => "垂直对齐",
        "drawTextOffsetX" => "偏移X",
        "drawTextOffsetY" => "偏移Y",
        "drawTextRotation" => "旋转角度",
        "drawTextStrokeWidth" => "描边粗细",
        "drawTextStrokeColor" => "描边颜色",
        "drawTextColor2" => "渐变颜色2",
        "drawTextGradientDirection" => "渐变方向",
        "drawTextLayoutDirection" => "排列方向",
        "drawTextDecoration" => "文字装饰",
        "drawTextSyncWithImage" => "同步画布大小",
        "drawTextSyncMode" => "画布同步模式",
        "drawTextGradientAngle" => "渐变角度",
        other => other,
    };
    label.to_owned()
}

pub fn xyz_fields(target: &str, loras_count: usize) -> Vec<String> {
    let mut fields: Vec<String> = vec![
        "seed",
        "steps",
        "cfg",
        "width",
        "height",
        "resolutionAspect",
        "resolutionMegapixels",
        "samplerName",
        "scheduler",
        "denoise",
        "positiveAppend",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    for index in 0..loras_count {
        fields.push(format!("loraName_{index}"));
        fields.push(format!("loraStrength_{index}"));
    }
    for suffix in [
        "loraAppendName_1",
        "loraAppendStrength_1",
        "loraAppendName_2",
        "loraAppendStrength_2",
        "drawTextText",
        "drawTextFont",
    ] {
        fields.push(suffix.to_owned());
    }
    if target == "anima" {
        for field in [
            "animaHiresPrePercent",
            "animaHiresPostPercent",
            "animaRefineSteps",
            "animaRefineCfg",
            "animaRefineDenoise",
        ] {
            fields.push(field.to_owned());
        }
        for (key, _) in ANIMA_STAGE_META {
            fields.push(format!("animaStage_{key}"));
        }
    }
    fields
}

#[derive(Debug, Clone, PartialEq)]
pub struct XyzPreset {
    pub label: String,
    pub axes: Vec<XyzAxis>,
}

pub fn xyz_presets(
    target: &str,
    loras_count: usize,
    samplers: &[String],
    schedulers: &[String],
) -> Vec<XyzPreset> {
    let sampler_values = if samplers.is_empty() {
        "euler, ddim".to_owned()
    } else {
        samplers
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    };
    let scheduler_values = if schedulers.is_empty() {
        "simple, karras".to_owned()
    } else {
        schedulers
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    };
    let lora_model_field = if loras_count > 0 {
        "loraName_0"
    } else {
        "loraAppendName_1"
    };
    let mut presets = vec![
        XyzPreset {
            label: "Seed".to_owned(),
            axes: vec![
                XyzAxis::new(true, "seed", "1,2,3"),
                XyzAxis::new(false, "cfg", "5,7"),
                XyzAxis::new(false, "steps", "20..30..10"),
            ],
        },
        XyzPreset {
            label: "CFG".to_owned(),
            axes: vec![
                XyzAxis::new(true, "cfg", "5,7,9"),
                XyzAxis::new(false, "steps", "20..30..10"),
                XyzAxis::new(false, "seed", "1,2"),
            ],
        },
        XyzPreset {
            label: "步数".to_owned(),
            axes: vec![
                XyzAxis::new(true, "steps", "20,26,32"),
                XyzAxis::new(false, "cfg", "5,7"),
                XyzAxis::new(false, "seed", "1,2"),
            ],
        },
        XyzPreset {
            label: "尺寸".to_owned(),
            axes: vec![
                XyzAxis::new(
                    true,
                    "resolutionAspect",
                    "1:1 (Square),3:4 (Portrait Standard)",
                ),
                XyzAxis::new(true, "resolutionMegapixels", "1,1.5"),
                XyzAxis::new(false, "seed", "1,2"),
            ],
        },
        XyzPreset {
            label: "采样器".to_owned(),
            axes: vec![
                XyzAxis::new(true, "samplerName", &sampler_values),
                XyzAxis::new(false, "seed", "1,2"),
                XyzAxis::new(false, "cfg", "5,7"),
            ],
        },
        XyzPreset {
            label: "调度器".to_owned(),
            axes: vec![
                XyzAxis::new(true, "scheduler", &scheduler_values),
                XyzAxis::new(false, "seed", "1,2"),
                XyzAxis::new(false, "cfg", "5,7"),
            ],
        },
        XyzPreset {
            label: "重绘幅度".to_owned(),
            axes: vec![
                XyzAxis::new(true, "denoise", "0.3,0.5,0.7"),
                XyzAxis::new(false, "seed", "1,2"),
                XyzAxis::new(false, "cfg", "5,7"),
            ],
        },
        XyzPreset {
            label: "LoRA 强度".to_owned(),
            axes: vec![
                XyzAxis::new(true, "loraStrength_0", "0.6,0.8,1"),
                XyzAxis::new(false, "seed", "1,2"),
                XyzAxis::new(false, "cfg", "5,7"),
            ],
        },
        XyzPreset {
            label: "LoRA 模型".to_owned(),
            axes: vec![
                XyzAxis::new(true, lora_model_field, "1..6"),
                XyzAxis::new(false, "seed", "1,2"),
                XyzAxis::new(false, "cfg", "5,7"),
            ],
        },
        XyzPreset {
            label: "提示词追加".to_owned(),
            axes: vec![
                XyzAxis::new(true, "positiveAppend", "cinematic lighting\nsoft light"),
                XyzAxis::new(false, "seed", "1,2"),
                XyzAxis::new(false, "cfg", "5,7"),
            ],
        },
        XyzPreset {
            label: "文字内容".to_owned(),
            axes: vec![
                XyzAxis::new(true, "drawTextText", "文字A\n文字B"),
                XyzAxis::new(false, "seed", "1,2"),
                XyzAxis::new(false, "cfg", "5,7"),
            ],
        },
    ];
    if target == "anima" {
        presets.push(XyzPreset {
            label: "Anima 放大".to_owned(),
            axes: vec![
                XyzAxis::new(true, "animaHiresPrePercent", "0,35,50"),
                XyzAxis::new(false, "animaHiresPostPercent", "0,20"),
                XyzAxis::new(false, "seed", "1,2"),
            ],
        });
    }
    presets
}

fn borrowed_draw_text<T>(
    patched: &T,
    combo: &XyzCombination,
    default_params: &BaseGenerationParams,
) -> T
where
    T: Serialize + DeserializeOwned + Clone,
{
    let Ok(mut value) = serde_json::to_value(patched) else {
        return patched.clone();
    };
    let base_draw_text = default_params
        .draw_text
        .as_ref()
        .and_then(|dt| serde_json::to_value(dt).ok())
        .or_else(|| value.get("drawText").cloned());
    let merged = match (base_draw_text, combo.patch.get("drawText")) {
        (Some(Value::Object(mut base)), Some(Value::Object(patch))) => {
            for (k, v) in patch {
                base.insert(k.clone(), v.clone());
            }
            Some(Value::Object(base))
        }
        (Some(base), Some(patch)) => Some(patch.clone()).or(Some(base)),
        (Some(base), None) => Some(base),
        (None, Some(patch)) => Some(patch.clone()),
        (None, None) => None,
    };
    if let Some(obj) = value.as_object_mut() {
        match merged {
            Some(draw_text) => {
                obj.insert("drawText".to_owned(), draw_text);
            }
            None => {
                obj.remove("drawText");
            }
        }
    }
    serde_json::from_value(value).unwrap_or_else(|_| patched.clone())
}

/// 对齐 `buildXyzPrompt`：按目标模板应用 patch（含借用文字特效页的 drawText）并调用既有 builder。
pub fn build_xyz_prompt(
    combo: &XyzCombination,
    target: &str,
    default_params: &BaseGenerationParams,
    multi_params: &MultiGenerationParams,
    highres_params: &HighresParams,
    anima_params: &AnimaGenerationParams,
    caps: AnimaCaps,
) -> ComfyPrompt {
    let wildcards = BTreeMap::new();
    if target == "anima" {
        let patched = apply_special_xyz_patch(anima_params, combo);
        let patched = borrowed_draw_text(&patched, combo, default_params);
        return build_anima_prompt(&patched, &wildcards, caps);
    }
    if target == "multi" {
        let mut patched = apply_special_xyz_patch(multi_params, combo);
        patched.sync_resolution_canvas();
        let prompt_append = combo
            .patch
            .get("positivePrompt")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !prompt_append.is_empty() {
            let joined: Vec<&str> = [multi_params.global_prompt.as_str(), prompt_append]
                .into_iter()
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .collect();
            patched.global_prompt = joined.join("\n");
        }
        let patched = borrowed_draw_text(&patched, combo, default_params);
        return build_multi_prompt(&patched, &wildcards);
    }
    if target == "highres" {
        let patched = apply_special_xyz_patch(highres_params, combo);
        let patched = borrowed_draw_text(&patched, combo, default_params);
        return build_highres_prompt(&patched, &wildcards);
    }
    let patched = apply_special_xyz_patch(default_params, combo);
    let patched = borrowed_draw_text(&patched, combo, default_params);
    build_default_prompt(&patched, &wildcards)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn base_params() -> BaseGenerationParams {
        BaseGenerationParams {
            checkpoint: "anything-v5-PrtRE.safetensors".to_owned(),
            positive_prompt: "base".to_owned(),
            width: 512,
            height: 768,
            seed: 1.0,
            randomize_seed: false,
            steps: 20,
            cfg: 7.0,
            sampler_name: "euler".to_owned(),
            scheduler: "simple".to_owned(),
            denoise: 1.0,
            filename_prefix: "test".to_owned(),
            loras: vec![crate::workflow::LoraSelection::new("demo", 1.0)],
            ..BaseGenerationParams::default()
        }
    }

    #[test]
    fn parses_comma_values_and_numeric_ranges() {
        assert_eq!(
            parse_axis_values("1, 2, 3", "steps", None),
            vec![
                XyzValue::Number(1.0),
                XyzValue::Number(2.0),
                XyzValue::Number(3.0)
            ]
        );
        assert_eq!(
            parse_axis_values("1..2..0.5", "cfg", None),
            vec![
                XyzValue::Number(1.0),
                XyzValue::Number(1.5),
                XyzValue::Number(2.0)
            ]
        );
        assert_eq!(
            parse_axis_values("3..1..1", "seed", None),
            vec![
                XyzValue::Number(3.0),
                XyzValue::Number(2.0),
                XyzValue::Number(1.0)
            ]
        );
        assert_eq!(
            parse_axis_values("euler, ddim", "samplerName", None),
            vec![
                XyzValue::Text("euler".to_owned()),
                XyzValue::Text("ddim".to_owned())
            ]
        );
    }

    #[test]
    fn expands_numeric_ranges_with_default_steps() {
        let values = parse_axis_values("0.4..1.0", "loraAppendStrength_1", None);
        let numbers: Vec<f64> = values
            .iter()
            .map(|v| match v {
                XyzValue::Number(n) => *n,
                _ => f64::NAN,
            })
            .collect();
        assert_eq!(numbers, vec![0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0]);

        let reversed = parse_axis_values("1.0..0.4", "loraAppendStrength_1", None);
        let numbers: Vec<f64> = reversed
            .iter()
            .map(|v| match v {
                XyzValue::Number(n) => *n,
                _ => f64::NAN,
            })
            .collect();
        assert_eq!(numbers, vec![1.0, 0.9, 0.8, 0.7, 0.6, 0.5, 0.4]);

        assert_eq!(
            parse_axis_values("0.4..1.0..0.2", "loraStrength_0", None),
            vec![
                XyzValue::Number(0.4),
                XyzValue::Number(0.6),
                XyzValue::Number(0.8),
                XyzValue::Number(1.0)
            ]
        );
        assert_eq!(
            parse_axis_values("1..3", "seed", None),
            vec![
                XyzValue::Number(1.0),
                XyzValue::Number(2.0),
                XyzValue::Number(3.0)
            ]
        );
        assert_eq!(
            parse_axis_values("0.2, 0.4..0.6", "loraAppendStrength_1", None),
            vec![
                XyzValue::Number(0.2),
                XyzValue::Number(0.4),
                XyzValue::Number(0.5),
                XyzValue::Number(0.6)
            ]
        );
        assert_eq!(
            parse_axis_values("0.4..", "cfg", None),
            vec![XyzValue::Text("0.4..".to_owned())]
        );
        assert_eq!(
            parse_axis_values("a..b", "cfg", None),
            vec![XyzValue::Text("a..b".to_owned())]
        );
        assert_eq!(
            parse_axis_values("a..b", "positiveAppend", None),
            vec![XyzValue::Text("a..b".to_owned())]
        );
    }

    #[test]
    fn expands_lora_library_ranges() {
        let lib: Vec<String> = [
            "a.safetensors",
            "b.safetensors",
            "c.safetensors",
            "d.safetensors",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let texts = |values: Vec<XyzValue>| -> Vec<String> {
            values
                .into_iter()
                .map(|v| match v {
                    XyzValue::Text(t) => t,
                    XyzValue::Number(n) => format_number(n),
                })
                .collect()
        };
        assert_eq!(
            texts(parse_axis_values("1..3", "loraName_0", Some(&lib))),
            vec!["a.safetensors", "b.safetensors", "c.safetensors"]
        );
        assert_eq!(
            texts(parse_axis_values("1..4..2", "loraName_0", Some(&lib))),
            vec!["a.safetensors", "c.safetensors"]
        );
        assert_eq!(
            texts(parse_axis_values("3..1", "loraName_0", Some(&lib))),
            vec!["c.safetensors", "b.safetensors", "a.safetensors"]
        );
        assert_eq!(
            texts(parse_axis_values("{2..3}", "loraName_0", Some(&lib))),
            vec!["b.safetensors", "c.safetensors"]
        );
        assert_eq!(
            texts(parse_axis_values("2", "loraName_0", Some(&lib))),
            vec!["b.safetensors"]
        );
        assert_eq!(texts(parse_axis_values("*", "loraName_0", Some(&lib))), lib);
        assert_eq!(
            texts(parse_axis_values("2..99", "loraName_0", Some(&lib))),
            vec!["b.safetensors", "c.safetensors", "d.safetensors"]
        );
        assert_eq!(
            texts(parse_axis_values(
                "a.safetensors, 2..3",
                "loraAppendName_1",
                Some(&lib)
            )),
            vec!["a.safetensors", "b.safetensors", "c.safetensors"]
        );

        let epochs: Vec<String> = [
            "my_model_123_epoch 1.safetensors",
            "my_model_123_epoch 2.safetensors",
            "other_model.safetensors",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        assert_eq!(
            texts(parse_axis_values("my_model*", "loraName_0", Some(&epochs))),
            vec![
                "my_model_123_epoch 1.safetensors",
                "my_model_123_epoch 2.safetensors"
            ]
        );
        assert_eq!(
            texts(parse_axis_values("*epoch 2*", "loraName_0", Some(&epochs))),
            vec!["my_model_123_epoch 2.safetensors"]
        );
        assert_eq!(
            texts(parse_axis_values(
                "my_model_123_epoch ?",
                "loraName_0",
                Some(&epochs)
            )),
            vec![
                "my_model_123_epoch 1.safetensors",
                "my_model_123_epoch 2.safetensors"
            ]
        );
        assert!(parse_axis_values("zzz*", "loraName_0", Some(&epochs)).is_empty());
        assert_eq!(
            texts(parse_axis_values(
                "my_model_epoch{1..6..2}",
                "loraName_0",
                Some(&epochs)
            )),
            vec!["my_model_epoch1", "my_model_epoch3", "my_model_epoch5"]
        );
        assert_eq!(
            texts(parse_axis_values(
                "my_model_epoch{1..2}",
                "loraName_0",
                None
            )),
            vec!["my_model_epoch1", "my_model_epoch2"]
        );
        assert_eq!(
            parse_axis_values("1..3", "loraName_0", None),
            vec![XyzValue::Text("1..3".to_owned())]
        );
        assert_eq!(
            parse_axis_values("1..3", "seed", None),
            vec![
                XyzValue::Number(1.0),
                XyzValue::Number(2.0),
                XyzValue::Number(3.0)
            ]
        );
    }

    #[test]
    fn builds_lora_model_combinations_from_library_ranges() {
        let lib = vec!["a.safetensors".to_owned(), "b.safetensors".to_owned()];
        let loras = vec![XyzLoraRef {
            name: "demo".to_owned(),
            display_name: None,
        }];
        let combos = build_xyz_combinations(
            &[XyzAxis::new(true, "loraName_0", "1..2")],
            &loras,
            None,
            &lib,
        );
        assert_eq!(combos.len(), 2);
        assert_eq!(combos[0].label, "替换 demo 模型=a.safetensors");
        assert_eq!(
            combos[1].patch["loras"][0],
            json!({"name": "__LORA_NAME_0__", "active": true, "strength": 0, "clipStrength": 0, "patchName": "b.safetensors"})
        );
    }

    #[test]
    fn builds_cartesian_combinations_in_stable_order() {
        let combos = build_xyz_combinations(
            &[
                XyzAxis::new(true, "steps", "10,20"),
                XyzAxis::new(true, "cfg", "5,7"),
                XyzAxis::new(false, "seed", "1,2"),
            ],
            &[],
            None,
            &[],
        );
        assert_eq!(combos.len(), 4);
        assert_eq!(
            Value::Object(combos[0].patch.clone()),
            json!({"steps": 10, "cfg": 5})
        );
        assert_eq!(
            Value::Object(combos[3].patch.clone()),
            json!({"steps": 20, "cfg": 7})
        );
        assert_eq!(combos[0].label, "Steps=10 / CFG=5");
        assert_eq!(combos[3].original_index, 3);
    }

    #[test]
    fn applies_prompt_append_and_first_lora_strength_patch() {
        let combos = build_xyz_combinations(
            &[
                XyzAxis::new(true, "positiveAppend", "detail"),
                XyzAxis::new(true, "loraStrength_0", "0.4"),
            ],
            &[XyzLoraRef {
                name: "demo".to_owned(),
                display_name: None,
            }],
            None,
            &[],
        );
        let patched = apply_special_xyz_patch(&base_params(), &combos[0]);
        assert_eq!(patched.positive_prompt, "base\ndetail");
        assert_eq!(patched.filename_suffix.as_deref(), Some("detail"));
        assert_eq!(patched.loras[0].strength, 0.4);
        assert_eq!(patched.loras[0].clip_strength, 0.4);
    }

    #[test]
    fn resolution_axes_patch_and_sync_size() {
        let mut params = base_params();
        params.resolution = Some(ResolutionParams::new("2:3 (Portrait Photo)", 0.95, 16));
        params.sync_resolution_size();
        let combos = build_xyz_combinations(
            &[
                XyzAxis::new(true, "resolutionAspect", "3:4 (Portrait Standard)"),
                XyzAxis::new(true, "resolutionMegapixels", "0.5,1"),
            ],
            &[],
            None,
            &[],
        );
        assert_eq!(combos.len(), 2);
        assert_eq!(
            Value::Object(combos[0].patch.clone()),
            json!({
                "resolution": {
                    "aspectRatio": "3:4 (Portrait Standard)",
                    "megapixels": 0.5
                }
            })
        );
        let patched = apply_special_xyz_patch(&params, &combos[0]);
        let res = patched.resolution.as_ref().unwrap();
        assert_eq!(res.aspect_ratio, "3:4 (Portrait Standard)");
        assert_eq!(res.megapixels, 0.5);
        assert_eq!(res.multiple, 16);
        assert_eq!((patched.width, patched.height), (624, 832));
        assert_eq!((patched.width, patched.height), res.size());
        let patched = apply_special_xyz_patch(&params, &combos[1]);
        let res = patched.resolution.as_ref().unwrap();
        assert_eq!(res.megapixels, 1.0);
        assert_eq!((patched.width, patched.height), (880, 1184));

        let aspect_only = build_xyz_combinations(
            &[XyzAxis::new(true, "resolutionAspect", "3:4")],
            &[],
            None,
            &[],
        );
        let patched = apply_special_xyz_patch(&params, &aspect_only[0]);
        let res = patched.resolution.as_ref().unwrap();
        assert_eq!(res.aspect_ratio, "3:4 (Portrait Standard)");
        assert_eq!(res.megapixels, 0.95);
        assert_eq!((patched.width, patched.height), res.size());

        let prompt = build_xyz_prompt(
            &aspect_only[0],
            "default",
            &params,
            &MultiGenerationParams::default(),
            &HighresParams::default(),
            &AnimaGenerationParams::default(),
            AnimaCaps::default(),
        );
        let selector = prompt
            .values()
            .find(|node| node.class_type == "ResolutionSelector")
            .expect("resolution selector");
        assert_eq!(
            selector.inputs["aspect_ratio"],
            json!("3:4 (Portrait Standard)")
        );
        assert_eq!(selector.inputs["megapixels"], json!(0.95));
        assert_eq!(selector.inputs["multiple"], json!(16));

        let legacy = build_xyz_combinations(
            &[
                XyzAxis::new(true, "width", "768"),
                XyzAxis::new(true, "height", "1024"),
            ],
            &[],
            None,
            &[],
        );
        let patched = apply_special_xyz_patch(&params, &legacy[0]);
        assert!(patched.resolution.is_none());
        assert_eq!((patched.width, patched.height), (768, 1024));

        let derived = apply_special_xyz_patch(&base_params(), &aspect_only[0]);
        let res = derived.resolution.as_ref().unwrap();
        assert_eq!(res.aspect_ratio, "3:4 (Portrait Standard)");
        assert_eq!((derived.width, derived.height), res.size());
    }

    #[test]
    fn uses_chinese_labels_for_ui_previews() {
        assert_eq!(field_label("width", &[]), "宽");
        assert_eq!(field_label("resolutionAspect", &[]), "宽高比");
        assert_eq!(field_label("resolutionMegapixels", &[]), "百万像素");
        assert_eq!(field_label("loraStrength_0", &[]), "LoRA 1 强度");
        assert_eq!(field_label("positiveAppend", &[]), "正向追加");
        assert_eq!(
            field_label("animaStage_handDetailer", &[]),
            "阶段：手部修复"
        );
    }

    #[test]
    fn anima_stage_axis_and_nested_merge() {
        let combos = build_xyz_combinations(
            &[XyzAxis::new(true, "animaStage_handDetailer", "on,off")],
            &[],
            None,
            &[],
        );
        assert_eq!(combos.len(), 2);
        assert_eq!(
            Value::Object(combos[0].patch.clone()),
            json!({"stages": {"handDetailer": true}})
        );
        assert_eq!(
            Value::Object(combos[1].patch.clone()),
            json!({"stages": {"handDetailer": false}})
        );
        assert_eq!(combos[0].label, "阶段：手部修复=on");

        for value in ["on", "true", "1", "开", "yes"] {
            let combos = build_xyz_combinations(
                &[XyzAxis::new(true, "animaStage_faceDetailer", value)],
                &[],
                None,
                &[],
            );
            assert_eq!(
                Value::Object(combos[0].patch.clone()),
                json!({"stages": {"faceDetailer": true}})
            );
        }
        for value in ["off", "false", "0", "关"] {
            let combos = build_xyz_combinations(
                &[XyzAxis::new(true, "animaStage_faceDetailer", value)],
                &[],
                None,
                &[],
            );
            assert_eq!(
                Value::Object(combos[0].patch.clone()),
                json!({"stages": {"faceDetailer": false}})
            );
        }

        let pre = build_xyz_combinations(
            &[XyzAxis::new(true, "animaHiresPrePercent", "50")],
            &[],
            None,
            &[],
        );
        assert_eq!(
            Value::Object(pre[0].patch.clone()),
            json!({"hires": {"prePercent": 50}})
        );
        let post = build_xyz_combinations(
            &[XyzAxis::new(true, "animaHiresPostPercent", "0")],
            &[],
            None,
            &[],
        );
        assert_eq!(
            Value::Object(post[0].patch.clone()),
            json!({"hires": {"postPercent": 0}})
        );
        let dn = build_xyz_combinations(
            &[XyzAxis::new(true, "animaRefineDenoise", "0.3")],
            &[],
            None,
            &[],
        );
        assert_eq!(
            Value::Object(dn[0].patch.clone()),
            json!({"refine": {"denoise": 0.3}})
        );

        let range = build_xyz_combinations(
            &[XyzAxis::new(true, "animaHiresPostPercent", "25..100..25")],
            &[],
            None,
            &[],
        );
        let values: Vec<f64> = range
            .iter()
            .map(|c| c.patch["hires"]["postPercent"].as_f64().unwrap())
            .collect();
        assert_eq!(values, vec![25.0, 50.0, 75.0, 100.0]);
    }

    #[test]
    fn anima_patch_merges_layers_and_guards_sd_params() {
        let mut params = AnimaGenerationParams::default();
        params.hires.pre_percent = 50.0;
        params.hires.post_percent = 50.0;
        params.stages.hand_detailer = true;
        params.stages.face_detailer = true;
        let original = params.clone();

        let combos = build_xyz_combinations(
            &[XyzAxis::new(true, "animaStage_handDetailer", "off")],
            &[],
            None,
            &[],
        );
        let patched = apply_special_xyz_patch(&params, &combos[0]);
        assert!(!patched.stages.hand_detailer);
        assert!(patched.stages.face_detailer);
        assert_eq!(
            patched.stages.hires_fix_post,
            original.stages.hires_fix_post
        );
        assert_eq!(patched.hires.post_percent, 50.0);
        assert!(params.stages.hand_detailer);

        let combos = build_xyz_combinations(
            &[
                XyzAxis::new(true, "animaStage_handDetailer", "on,off"),
                XyzAxis::new(true, "animaHiresPostPercent", "25,50"),
            ],
            &[],
            None,
            &[],
        );
        assert_eq!(combos.len(), 4);
        let patched = apply_special_xyz_patch(&AnimaGenerationParams::default(), &combos[3]);
        assert!(!patched.stages.hand_detailer);
        assert_eq!(patched.hires.post_percent, 50.0);

        let sd = base_params();
        for combo in [
            &build_xyz_combinations(
                &[XyzAxis::new(true, "animaStage_handDetailer", "off")],
                &[],
                None,
                &[],
            )[0],
            &build_xyz_combinations(
                &[XyzAxis::new(true, "animaHiresPostPercent", "25")],
                &[],
                None,
                &[],
            )[0],
            &build_xyz_combinations(
                &[XyzAxis::new(true, "animaRefineSteps", "8")],
                &[],
                None,
                &[],
            )[0],
        ] {
            let patched = apply_special_xyz_patch(&sd, combo);
            let value = serde_json::to_value(&patched).unwrap();
            assert!(value.get("stages").is_none());
            assert!(value.get("hires").is_none());
            assert!(value.get("refine").is_none());
            assert_eq!(patched.checkpoint, "anything-v5-PrtRE.safetensors");
        }

        let combos = build_xyz_combinations(&[XyzAxis::new(true, "cfg", "5,7")], &[], None, &[]);
        assert_eq!(combos[0].patch["cfg"], json!(5));
        assert_eq!(combos[1].patch["cfg"], json!(7));
        assert_eq!(
            apply_special_xyz_patch(&AnimaGenerationParams::default(), &combos[1])
                .base
                .cfg,
            7.0
        );
        assert_eq!(apply_special_xyz_patch(&base_params(), &combos[1]).cfg, 7.0);
    }

    #[test]
    fn excluded_indices_skip_combinations_but_keep_original_index() {
        let axes = [
            XyzAxis::new(true, "steps", "10,20"),
            XyzAxis::new(true, "cfg", "5,7"),
        ];
        let excluded: HashSet<usize> = [1usize, 2].into_iter().collect();
        let combos = build_xyz_combinations(&axes, &[], Some(&excluded), &[]);
        assert_eq!(combos.len(), 2);
        assert_eq!(combos[0].original_index, 0);
        assert_eq!(combos[1].original_index, 3);
        assert_eq!(combos[1].label, "Steps=20 / CFG=7");
    }

    #[test]
    fn append_lora_and_name_patch() {
        let combos = build_xyz_combinations(
            &[
                XyzAxis::new(true, "loraAppendName_1", "extra.safetensors"),
                XyzAxis::new(true, "loraAppendStrength_1", "0.5"),
                XyzAxis::new(true, "loraName_0", "renamed.safetensors"),
            ],
            &[XyzLoraRef {
                name: "demo".to_owned(),
                display_name: None,
            }],
            None,
            &[],
        );
        let patched = apply_special_xyz_patch(&base_params(), &combos[0]);
        assert_eq!(patched.loras.len(), 2);
        assert_eq!(patched.loras[0].name, "renamed.safetensors");
        assert_eq!(patched.loras[1].name, "extra.safetensors");
        assert_eq!(patched.loras[1].strength, 0.5);
        assert_eq!(patched.loras[1].clip_strength, 0.5);
    }

    #[test]
    fn draw_text_axis_merges_with_borrowed_config() {
        let mut default_params = base_params();
        let draw_text = crate::workflow::DrawTextParams {
            enabled: true,
            text: "hello".to_owned(),
            size: 64.0,
            ..crate::workflow::DrawTextParams::default()
        };
        default_params.draw_text = Some(draw_text);

        let combos = build_xyz_combinations(
            &[XyzAxis::new(true, "drawTextText", "A\nB")],
            &[],
            None,
            &[],
        );
        assert_eq!(combos.len(), 2);
        assert_eq!(
            Value::Object(combos[0].patch.clone()),
            json!({"drawText": {"text": "A", "enabled": true}})
        );
        let prompt = build_xyz_prompt(
            &combos[0],
            "default",
            &default_params,
            &MultiGenerationParams::default(),
            &HighresParams::default(),
            &AnimaGenerationParams::default(),
            AnimaCaps::default(),
        );
        let draw_node = prompt
            .values()
            .find(|node| node.class_type == "DrawTextAdvanced")
            .expect("draw text node");
        assert_eq!(draw_node.inputs["text"], json!("A"));
        assert_eq!(draw_node.inputs["size"].as_f64(), Some(64.0));
    }

    #[test]
    fn build_xyz_prompt_dispatches_by_target() {
        let combo =
            build_xyz_combinations(&[XyzAxis::new(true, "cfg", "5")], &[], None, &[]).remove(0);
        let default_prompt = build_xyz_prompt(
            &combo,
            "default",
            &base_params(),
            &MultiGenerationParams::default(),
            &HighresParams::default(),
            &AnimaGenerationParams::default(),
            AnimaCaps::default(),
        );
        assert_eq!(default_prompt["1"].class_type, "CheckpointLoaderSimple");
        assert_eq!(default_prompt["6"].inputs["cfg"].as_f64(), Some(5.0));

        let mut anima = AnimaGenerationParams::default();
        anima.model_stack.unet_name = "anima.safetensors".to_owned();
        anima.model_stack.clip_name = "clip.safetensors".to_owned();
        anima.model_stack.vae_name = "vae.safetensors".to_owned();
        let anima_prompt = build_xyz_prompt(
            &combo,
            "anima",
            &base_params(),
            &MultiGenerationParams::default(),
            &HighresParams::default(),
            &anima,
            AnimaCaps::default(),
        );
        assert_eq!(anima_prompt["1"].class_type, "UNETLoader");
        assert_eq!(anima_prompt["5"].inputs["cfg"].as_f64(), Some(5.0));

        let multi = MultiGenerationParams {
            global_prompt: "global".to_owned(),
            ..MultiGenerationParams::default()
        };
        let append_combo = build_xyz_combinations(
            &[XyzAxis::new(true, "positiveAppend", "extra")],
            &[],
            None,
            &[],
        )
        .remove(0);
        let multi_prompt = build_xyz_prompt(
            &append_combo,
            "multi",
            &base_params(),
            &multi,
            &HighresParams::default(),
            &AnimaGenerationParams::default(),
            AnimaCaps::default(),
        );
        let mce = multi_prompt
            .values()
            .find(|node| node.class_type == "MultiCharacterEditorNode")
            .expect("mce node");
        let config: Value =
            serde_json::from_str(mce.inputs["mce_config"].as_str().unwrap()).unwrap();
        assert_eq!(config["global_prompt"], json!("global\nextra"));
    }

    #[test]
    fn presets_cover_targets_and_fields() {
        let presets = xyz_presets("default", 0, &[], &[]);
        assert_eq!(presets.len(), 11);
        assert_eq!(presets[0].label, "Seed");
        assert_eq!(presets[4].axes[0].values, "euler, ddim");
        assert_eq!(presets[8].axes[0].field, "loraAppendName_1");
        let anima_presets = xyz_presets("anima", 2, &["euler".to_owned()], &["simple".to_owned()]);
        assert_eq!(anima_presets.len(), 12);
        assert_eq!(anima_presets[11].label, "Anima 放大");
        assert_eq!(anima_presets[8].axes[0].field, "loraName_0");
        assert_eq!(anima_presets[4].axes[0].values, "euler");

        assert_eq!(presets[3].axes[0].field, "resolutionAspect");
        assert_eq!(presets[3].axes[1].field, "resolutionMegapixels");

        let fields = xyz_fields("anima", 1);
        assert!(fields.contains(&"resolutionAspect".to_owned()));
        assert!(fields.contains(&"resolutionMegapixels".to_owned()));
        assert!(fields.contains(&"loraName_0".to_owned()));
        assert!(fields.contains(&"loraStrength_0".to_owned()));
        assert!(fields.contains(&"animaStage_handDetailer".to_owned()));
        assert!(!xyz_fields("default", 0).contains(&"animaStage_handDetailer".to_owned()));
    }
}
