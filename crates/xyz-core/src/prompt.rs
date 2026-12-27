//! 提示词工具领域层（S2.21）：词条模型、导入导出、标签解析与权重、lint、动态提示词/通配符、
//! 本地词典翻译索引与追加词条（对齐 `lib/promptLibrary.ts` / `promptUtils.ts` / `promptLint.ts` /
//! `dynamicPrompt.ts` / `wildcards.ts` / `promptAppend.ts` / `components/PromptEditorData.ts`）。
//!
//! 索引约定：与 TS 的 UTF-16 码元下标不同，这里所有 `start`/`end`/`group_start`/`group_end`
//! 都是 **UTF-8 字节下标**（Rust 字符串切片安全）；UI 侧在需要与 egui 字符下标互转时自行换算。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::workflow::{hash_seed, Mulberry32};

pub use crate::wheel::{is_candidate_record, normalize_category, PromptRecord, MAX_TAG_LENGTH};

pub const EXCLUDED_SCOPES: [&str; 1] = ["negative_default"];
pub const R18_SCOPES: [&str; 1] = ["r18"];
pub const PROMPT_LIBRARY_URL: &str = "/data/prompt-library/all_prompts_merged.cleaned.json";
pub const PROMPTS_STATE_URL: &str = "/api/prompts";
pub const TOKEN_WARN_THRESHOLD: usize = 220;
pub const WILDCARD_FILES: [&str; 4] = ["styles", "lighting", "camera", "quality"];
pub const SIDEBAR_PAGE_SIZE: usize = 24;
pub const RECENTS_LIMIT: usize = 100;

fn null_to_empty<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

/// 提示词词条（内置词库 / 我的词条 / 模板投影共用；对齐 `PromptEntry`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptEntry {
    #[serde(default, deserialize_with = "null_to_empty")]
    pub id: String,
    #[serde(default, deserialize_with = "null_to_empty")]
    pub source: String,
    #[serde(default, deserialize_with = "null_to_empty")]
    pub category: String,
    #[serde(default, deserialize_with = "null_to_empty")]
    pub subcategory: String,
    #[serde(default, deserialize_with = "null_to_empty")]
    pub scope: String,
    #[serde(default, deserialize_with = "null_to_empty")]
    pub text_en: String,
    #[serde(default, deserialize_with = "null_to_empty")]
    pub text_zh: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_text: Option<String>,
}

impl PromptEntry {
    pub fn to_record(&self) -> PromptRecord {
        PromptRecord {
            text_en: self.text_en.clone(),
            text_zh: if self.text_zh.is_empty() {
                None
            } else {
                Some(self.text_zh.clone())
            },
            category: if self.category.is_empty() {
                None
            } else {
                Some(self.category.clone())
            },
            scope: if self.scope.is_empty() {
                None
            } else {
                Some(self.scope.clone())
            },
        }
    }

    pub fn is_candidate(&self, allow_r18: bool) -> bool {
        is_candidate_record(&self.to_record(), allow_r18)
    }
}

/// 可移植词条：只含语义字段，不带本地 id / search_text（对齐 `PortablePromptEntry`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortablePromptEntry {
    pub source: String,
    pub category: String,
    pub subcategory: String,
    pub scope: String,
    pub text_en: String,
    pub text_zh: String,
}

/// 导出：自定义词条 → 可移植形状（空字段补默认值）。
pub fn to_portable_entries(entries: &[PromptEntry]) -> Vec<PortablePromptEntry> {
    entries
        .iter()
        .map(|entry| PortablePromptEntry {
            source: if entry.source.is_empty() {
                "本地文件".to_owned()
            } else {
                entry.source.clone()
            },
            category: if entry.category.is_empty() {
                "未分类".to_owned()
            } else {
                entry.category.clone()
            },
            subcategory: entry.subcategory.clone(),
            scope: if entry.scope.is_empty() {
                "default".to_owned()
            } else {
                entry.scope.clone()
            },
            text_en: entry.text_en.clone(),
            text_zh: entry.text_zh.clone(),
        })
        .collect()
}

fn fnv1a(input: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for unit in input.encode_utf16() {
        h ^= unit as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

fn custom_id(stamp: i64, index: usize, seed: &str) -> String {
    let hash = fnv1a(&format!("{stamp}:{index}:{seed}"));
    format!("custom-{stamp}-{index}-{hash:08x}")
}

fn value_string(item: &Value, key: &str) -> Option<String> {
    item.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// 导入：任意外部 JSON 数组 → PromptEntry。逐条补默认值，丢掉中英文都空的条目。
/// 非数组直接报错；缺 text_zh 时回退到 name 字段（兼容旧词库格式）。
pub fn normalize_imported_entries(raw: &Value, stamp: i64) -> Result<Vec<PromptEntry>, String> {
    let Some(items) = raw.as_array() else {
        return Err("JSON must be an array".to_owned());
    };
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let text_en = value_string(item, "text_en").unwrap_or_default();
        let text_zh = match value_string(item, "text_zh") {
            Some(value) if !value.is_empty() => value,
            _ => value_string(item, "name").unwrap_or_default(),
        };
        if text_en.is_empty() && text_zh.is_empty() {
            continue;
        }
        let source = value_string(item, "source")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "本地文件".to_owned());
        let category = value_string(item, "category")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "未分类".to_owned());
        let subcategory = value_string(item, "subcategory").unwrap_or_default();
        let scope = value_string(item, "scope")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "default".to_owned());
        out.push(PromptEntry {
            id: custom_id(stamp, index, &format!("{text_en}:{text_zh}")),
            source,
            category,
            subcategory,
            scope,
            text_en,
            text_zh,
            search_text: None,
        });
    }
    Ok(out)
}

/// 网络导入：与本地导入同一套归一化，只是默认来源为「网络导入」。
pub fn normalize_network_entries(raw: &Value, stamp: i64) -> Result<Vec<PromptEntry>, String> {
    let Some(items) = raw.as_array() else {
        return Err("JSON format must be an array".to_owned());
    };
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let text_en = value_string(item, "text_en").unwrap_or_default();
        let text_zh = match value_string(item, "text_zh") {
            Some(value) if !value.is_empty() => value,
            _ => value_string(item, "name").unwrap_or_default(),
        };
        if text_en.is_empty() && text_zh.is_empty() {
            continue;
        }
        let source = value_string(item, "source")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "网络导入".to_owned());
        let category = value_string(item, "category")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "未分类".to_owned());
        let subcategory = value_string(item, "subcategory").unwrap_or_default();
        let scope = value_string(item, "scope")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "default".to_owned());
        out.push(PromptEntry {
            id: custom_id(stamp, index, &format!("{text_en}:{text_zh}")),
            source,
            category,
            subcategory,
            scope,
            text_en,
            text_zh,
            search_text: None,
        });
    }
    Ok(out)
}

/// 批量文本导入：每行 `中文, 英文, 分类`（逗号 / 制表符 / 全角逗号分隔）。
pub fn parse_imported_lines(content: &str, stamp: i64, source: &str) -> Vec<PromptEntry> {
    let mut out = Vec::new();
    for (index, line) in content.lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split([',', '\t', '，']).map(str::trim).collect();
        if parts.len() < 2 {
            continue;
        }
        let text_zh = parts[0].to_owned();
        let text_en = parts[1].to_owned();
        let category = parts
            .get(2)
            .filter(|s| !s.is_empty())
            .map(|s| (*s).to_owned())
            .unwrap_or_else(|| "批量导入".to_owned());
        out.push(PromptEntry {
            id: custom_id(stamp, index, &format!("{text_en}:{text_zh}")),
            source: source.to_owned(),
            category,
            subcategory: String::new(),
            scope: "default".to_owned(),
            text_en,
            text_zh,
            search_text: None,
        });
    }
    out
}

/* ------------------------------------------------------------------ *
 * 本地词典翻译索引（对齐 `buildTranslationIndex` / `lookupTranslation`）
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TranslationDirection {
    #[default]
    Zh2En,
    En2Zh,
}

impl TranslationDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Zh2En => "zh2en",
            Self::En2Zh => "en2zh",
        }
    }

    pub fn parse(value: &str) -> Self {
        if value == "en2zh" {
            Self::En2Zh
        } else {
            Self::Zh2En
        }
    }

    pub fn langpair(self) -> &'static str {
        match self {
            Self::Zh2En => "zh|en",
            Self::En2Zh => "en|zh",
        }
    }

    pub fn source_lang(self) -> &'static str {
        match self {
            Self::Zh2En => "zh",
            Self::En2Zh => "en",
        }
    }

    pub fn target_lang(self) -> &'static str {
        match self {
            Self::Zh2En => "en",
            Self::En2Zh => "zh",
        }
    }
}

/// 翻译用的精确匹配索引：同一条词条同时登记英文与中文两个 key，同名只保留最先出现的那条。
pub fn build_translation_index(entries: &[PromptEntry]) -> HashMap<String, usize> {
    let mut index: HashMap<String, usize> = HashMap::with_capacity(entries.len() * 2);
    for (i, entry) in entries.iter().enumerate() {
        let en = entry.text_en.to_lowercase();
        if !en.is_empty() {
            index.entry(format!("en:{en}")).or_insert(i);
        }
        let zh = entry.text_zh.to_lowercase();
        if !zh.is_empty() {
            index.entry(format!("zh:{zh}")).or_insert(i);
        }
    }
    index
}

/// 从索引取一条：direction 与 key 前缀一一对应（en2zh 查英文词条，zh2en 查中文词条）。
pub fn lookup_translation<'a>(
    index: &HashMap<String, usize>,
    entries: &'a [PromptEntry],
    text: &str,
    direction: TranslationDirection,
) -> Option<&'a PromptEntry> {
    let lower = text.trim().to_lowercase();
    let prefix = match direction {
        TranslationDirection::En2Zh => "en:",
        TranslationDirection::Zh2En => "zh:",
    };
    index
        .get(&format!("{prefix}{lower}"))
        .and_then(|i| entries.get(*i))
}

/* ------------------------------------------------------------------ *
 * 标签解析与权重（对齐 `lib/promptUtils.ts`）
 * ------------------------------------------------------------------ */

fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn round2(value: f64) -> f64 {
    js_round(value * 100.0) / 100.0
}

/// JS `Number → String` 对权重这类一位/两位小数的输出（1.2 → "1.2"，2.0 → "2"）。
pub fn format_weight(weight: f64) -> String {
    format!("{weight}")
}

#[derive(Debug, Clone, PartialEq)]
pub struct PromptMember {
    pub word: String,
    pub weight: f64,
    pub dynamic: bool,
    pub broken: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PromptTag {
    pub text: String,
    pub word: String,
    pub weight: f64,
    pub dynamic: bool,
    pub broken: bool,
    pub start: usize,
    pub end: usize,
    pub group_start: usize,
    pub group_end: usize,
    pub members: Vec<PromptMember>,
    pub member_index: usize,
}

enum Node {
    Leaf {
        text: String,
        start: usize,
        end: usize,
        dynamic: bool,
        broken: bool,
    },
    Group {
        start: usize,
        end: usize,
        mult: f64,
        content_start: usize,
        content_end: usize,
    },
}

struct LeafData {
    word: String,
    weight: f64,
    dynamic: bool,
    broken: bool,
    start: usize,
    end: usize,
}

struct GroupCtx {
    start: usize,
    end: usize,
    members: Vec<PromptMember>,
    leafs: Vec<LeafData>,
}

fn explicit_weight_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)^(.+?):\s*(-?[0-9.]+)\s*$").expect("valid regex"))
}

/// 在 `[from, to)` 内按「顶层逗号」切分：只有 braceDepth 与 parenDepth 同时为 0 的逗号才切。
fn split_top(text: &str, from: usize, to: usize) -> Vec<(usize, usize)> {
    let mut segments = Vec::new();
    let mut brace = 0i32;
    let mut paren = 0i32;
    let mut seg_start = from;
    let mut chars = text[from..to].char_indices();
    while let Some((off, ch)) = chars.next() {
        let i = from + off;
        if ch == '\\' {
            chars.next();
            continue;
        }
        match ch {
            '{' => brace += 1,
            '}' => brace = (brace - 1).max(0),
            '(' if brace == 0 => paren += 1,
            ')' if brace == 0 => paren = (paren - 1).max(0),
            ',' if brace == 0 && paren == 0 => {
                if !text[seg_start..i].trim().is_empty() {
                    segments.push((seg_start, i));
                }
                seg_start = i + 1;
            }
            _ => {}
        }
    }
    if !text[seg_start..to].trim().is_empty() {
        segments.push((seg_start, to));
    }
    segments
}

fn build_node(text: &str, seg_start: usize, seg_end: usize) -> Node {
    let raw = &text[seg_start..seg_end];
    let trimmed = raw.trim();
    let lead = raw.len() - raw.trim_start().len();
    let abs_start = seg_start + lead;
    let abs_end = abs_start + trimmed.len();

    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return Node::Leaf {
            text: trimmed.to_owned(),
            start: abs_start,
            end: abs_end,
            dynamic: true,
            broken: false,
        };
    }

    let open = raw.find('(');
    let close = raw.rfind(')');
    let is_paren_wrapped = match (open, close) {
        (Some(o), Some(c)) => c > o && trimmed.starts_with('(') && trimmed.ends_with(')'),
        _ => false,
    };
    if is_paren_wrapped {
        let (o, c) = (open.expect("open"), close.expect("close"));
        let group_start = seg_start + o;
        let group_end = seg_start + c + 1;
        let inner = &raw[o + 1..c];
        if let Some(caps) = explicit_weight_re().captures(inner) {
            let word = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let weight = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            if let Ok(mult) = weight.parse::<f64>() {
                return Node::Group {
                    start: group_start,
                    end: group_end,
                    mult,
                    content_start: group_start + 1,
                    content_end: group_start + 1 + word.len(),
                };
            }
        }
        return Node::Group {
            start: group_start,
            end: group_end,
            mult: 1.1,
            content_start: group_start + 1,
            content_end: group_end - 1,
        };
    }

    let broken = trimmed.contains('(') || trimmed.contains(')');
    Node::Leaf {
        text: trimmed.to_owned(),
        start: abs_start,
        end: abs_end,
        dynamic: false,
        broken,
    }
}

fn flatten(
    node: Node,
    text: &str,
    mult: f64,
    out: &mut Vec<PromptTag>,
    outer: Option<&mut GroupCtx>,
) {
    match node {
        Node::Leaf {
            text: word,
            start,
            end,
            dynamic,
            broken,
        } => {
            let weight = round2(mult);
            let leaf = LeafData {
                word: word.clone(),
                weight,
                dynamic,
                broken,
                start,
                end,
            };
            match outer {
                Some(ctx) => {
                    ctx.members.push(PromptMember {
                        word: leaf.word.clone(),
                        weight,
                        dynamic,
                        broken,
                    });
                    ctx.leafs.push(leaf);
                }
                None => {
                    out.push(PromptTag {
                        text: word.clone(),
                        word: word.clone(),
                        weight,
                        dynamic,
                        broken,
                        start,
                        end,
                        group_start: start,
                        group_end: end,
                        members: vec![PromptMember {
                            word,
                            weight,
                            dynamic,
                            broken,
                        }],
                        member_index: 0,
                    });
                }
            }
        }
        Node::Group {
            start,
            end,
            mult: node_mult,
            content_start,
            content_end,
        } => {
            let child_mult = round2(mult * node_mult);
            let is_outer_group = outer.is_none();
            let mut local = GroupCtx {
                start,
                end,
                members: Vec::new(),
                leafs: Vec::new(),
            };
            let ctx: &mut GroupCtx = match outer {
                Some(outer_ctx) => outer_ctx,
                None => &mut local,
            };
            for (seg_start, seg_end) in split_top(text, content_start, content_end) {
                flatten(
                    build_node(text, seg_start, seg_end),
                    text,
                    child_mult,
                    out,
                    Some(&mut *ctx),
                );
            }
            if is_outer_group {
                for (index, leaf) in ctx.leafs.iter().enumerate() {
                    out.push(PromptTag {
                        text: leaf.word.clone(),
                        word: leaf.word.clone(),
                        weight: leaf.weight,
                        dynamic: leaf.dynamic,
                        broken: leaf.broken,
                        start: leaf.start,
                        end: leaf.end,
                        group_start: ctx.start,
                        group_end: ctx.end,
                        members: ctx.members.clone(),
                        member_index: index,
                    });
                }
            }
        }
    }
}

/// 把提示词解析成可独立操作的标签块。
///
/// 语法规约：`(...)` 内的逗号是 tag 分隔符，括号给组内每个词乘 1.1；`{a|b, c}` 内的逗号
/// 不是分隔符（动态提示词整块不可拆）；`weight` 是有效权重（已含所有外层括号的乘数）。
pub fn parse_prompt_tags(text: &str) -> Vec<PromptTag> {
    let mut tags = Vec::new();
    for (seg_start, seg_end) in split_top(text, 0, text.len()) {
        flatten(
            build_node(text, seg_start, seg_end),
            text,
            1.0,
            &mut tags,
            None,
        );
    }
    tags
}

/// 调整某个标签块的权重；位于括号组内时把整个组重写为逐词权重（展平）。
pub fn adjust_weight_for_tag(text: &str, tag: &PromptTag, delta: f64) -> String {
    if tag.dynamic || tag.broken {
        return text.to_owned();
    }
    let next_weight = round2(tag.weight + delta);
    let rendered = tag
        .members
        .iter()
        .enumerate()
        .map(|(index, member)| {
            if member.dynamic || member.broken {
                return member.word.clone();
            }
            let weight = if index == tag.member_index {
                next_weight
            } else {
                member.weight
            };
            if weight == 1.0 {
                member.word.clone()
            } else {
                format!("({}:{})", member.word, format_weight(weight))
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{}{}{}",
        &text[..tag.group_start],
        rendered,
        &text[tag.group_end..]
    )
}

/// Ctrl/Cmd + ↑/↓ 调权重的纯函数版本：返回 `(新文本, 新选区起点, 新选区终点)`（字节下标）。
/// 光标落在标签块内走 `adjust_weight_for_tag`；否则按 `,()` 边界扩词后加权。
pub fn handle_prompt_weight_adjustment(
    text: &str,
    sel_start: usize,
    sel_end: usize,
    delta: f64,
) -> Option<(String, usize, usize)> {
    let mut start = sel_start.min(text.len());
    let mut end = sel_end.min(text.len());
    if start == end {
        if let Some(tag) = parse_prompt_tags(text)
            .into_iter()
            .find(|tag| start >= tag.start && start <= tag.end)
        {
            if tag.dynamic || tag.broken {
                return None;
            }
            let next = adjust_weight_for_tag(text, &tag, delta);
            if next == text {
                return None;
            }
            let replaced = tag.group_end - tag.group_start;
            let next_length = next.len() - (text.len() - replaced);
            return Some((next, tag.group_start, tag.group_start + next_length));
        }
    }
    if start == end {
        let is_boundary = |ch: Option<char>| match ch {
            None => true,
            Some(c) => c.is_whitespace() || matches!(c, ',' | '(' | ')' | '\n'),
        };
        let prev = text[..start].chars().next_back();
        let next_ch = text[start..].chars().next();
        if is_boundary(prev) && is_boundary(next_ch) {
            return None;
        }
        while start > 0 {
            let c = text[..start].chars().next_back().expect("char");
            if matches!(c, ',' | '(' | ')' | '\n') {
                break;
            }
            start -= c.len_utf8();
        }
        while end < text.len() {
            let c = text[end..].chars().next().expect("char");
            if matches!(c, ',' | '(' | ')' | '\n') {
                break;
            }
            end += c.len_utf8();
        }
        while start < end {
            let c = text[start..end].chars().next().expect("char");
            if !c.is_whitespace() {
                break;
            }
            start += c.len_utf8();
        }
        while end > start {
            let c = text[start..end].chars().next_back().expect("char");
            if !c.is_whitespace() {
                break;
            }
            end -= c.len_utf8();
        }
        if start == end {
            return None;
        }
    }
    let mut selected = &text[start..end];
    if selected.starts_with('(') && selected.ends_with(')') {
        selected = &selected[1..selected.len() - 1];
    }
    let weight = round2(1.0 + delta);
    let new_str = if weight == 1.0 {
        selected.to_owned()
    } else {
        format!("({selected}:{})", format_weight(weight))
    };
    let new_text = format!("{}{}{}", &text[..start], new_str, &text[end..]);
    let new_end = start + new_str.len();
    Some((new_text, start, new_end))
}

/* ------------------------------------------------------------------ *
 * 提示词 lint（对齐 `lib/promptLint.ts`）
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LintSeverity {
    Error,
    Warning,
    Info,
}

impl LintSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptLintIssue {
    pub code: &'static str,
    pub severity: LintSeverity,
    pub message: String,
    pub start: usize,
    pub end: usize,
    pub fixable: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PromptLintContext {
    pub lora_names: Vec<String>,
    pub wildcard_names: Vec<String>,
}

/// 已安装 LoRA 名归一化：取路径末段、去扩展名、trim、小写。
pub fn normalize_model_name(name: &str) -> String {
    let replaced = name.replace('\\', "/");
    let base = replaced.rsplit('/').next().unwrap_or(name);
    let lower = base.to_lowercase();
    let stripped = lower
        .strip_suffix(".safetensors")
        .or_else(|| lower.strip_suffix(".pt"))
        .or_else(|| lower.strip_suffix(".ckpt"))
        .or_else(|| lower.strip_suffix(".bin"))
        .unwrap_or(&lower);
    stripped.trim().to_lowercase()
}

pub fn estimate_tokens(text: &str) -> usize {
    let mut words = 0usize;
    for chunk in text.split([',', '，', '\n']) {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }
        words += chunk.split_whitespace().count();
    }
    (words as f64 * 1.33).ceil() as usize
}

struct ParenGroup {
    start: usize,
    end: usize,
    inner: String,
}

fn scan_parenthesized(text: &str) -> Vec<ParenGroup> {
    let mut groups = Vec::new();
    let mut open: Option<usize> = None;
    let mut chars = text.char_indices();
    while let Some((i, ch)) = chars.next() {
        if ch == '\\' {
            chars.next();
            continue;
        }
        if ch == '(' && open.is_none() {
            open = Some(i);
        } else if ch == ')' {
            if let Some(start) = open.take() {
                groups.push(ParenGroup {
                    start,
                    end: i,
                    inner: text[start + 1..i].to_owned(),
                });
            }
        }
    }
    groups
}

fn weight_from_group(inner: &str) -> Option<(String, String)> {
    let idx = inner.rfind(':')?;
    Some((
        inner[..idx].trim().to_owned(),
        inner[idx + 1..].trim().to_owned(),
    ))
}

fn is_numeric(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed == "." {
        return false;
    }
    let body = trimmed.strip_prefix('-').unwrap_or(trimmed);
    !body.is_empty() && body.chars().all(|c| c.is_ascii_digit() || c == '.')
}

fn empty_segments_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r",\s*,+|^\s*[,，]\s*|[,，]\s*$").expect("valid regex"))
}

fn lora_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)<lora:([^:>]+):[^>]*>").expect("valid regex"))
}

fn wildcard_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"__([A-Za-z0-9_\u{4e00}-\u{9fa5}-]+?)__").expect("valid regex"))
}

fn choice_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{([^{}]*)\}").expect("valid regex"))
}

fn cleanup_dup_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r",(\s*,)+").expect("valid regex"))
}

fn cleanup_lead_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\s*[,，]+\s*").expect("valid regex"))
}

fn cleanup_trail_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[,，]+\s*$").expect("valid regex"))
}

/// 清理被挖空的位置残留的分隔逗号（连续逗号压成一个、去掉首尾多余逗号）。
pub fn cleanup_prompt_separators(text: &str) -> String {
    let step1 = cleanup_dup_re().replace_all(text, ",");
    let step2 = cleanup_lead_re().replace(&step1, "");
    cleanup_trail_re().replace(&step2, "").into_owned()
}

/// 去除重复词条：保留有效权重最大的那次出现（并列保留最早），只删单成员标签，从后往前删。
pub fn dedupe_prompt_tags(text: &str) -> String {
    let tags = parse_prompt_tags(text);
    let mut survivor: HashMap<String, usize> = HashMap::new();
    for (index, tag) in tags.iter().enumerate() {
        let key = tag.word.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        match survivor.get(&key) {
            Some(&current) if tags[current].weight >= tag.weight => {}
            _ => {
                survivor.insert(key, index);
            }
        }
    }
    let mut removable: Vec<usize> = tags
        .iter()
        .enumerate()
        .filter(|(index, tag)| {
            let key = tag.word.trim().to_lowercase();
            if key.is_empty() || survivor.get(&key) == Some(index) {
                return false;
            }
            tag.members.len() == 1
        })
        .map(|(index, _)| index)
        .collect();
    if removable.is_empty() {
        return text.to_owned();
    }
    removable.sort_by(|a, b| tags[*b].group_start.cmp(&tags[*a].group_start));
    let mut next = text.to_owned();
    for index in removable {
        let tag = &tags[index];
        next.replace_range(tag.group_start..tag.group_end, "");
    }
    cleanup_prompt_separators(&next)
}

/// 应用某类 lint 修复（按 issue.code 分派）。
pub fn apply_lint_fix(text: &str, code: &str) -> String {
    match code {
        "full_width_comma" => text.replace('，', ", "),
        "empty_segments" => cleanup_prompt_separators(text),
        "duplicate_tokens" => dedupe_prompt_tags(text),
        _ => text.to_owned(),
    }
}

/// 依次应用全部可修复项。
pub fn apply_all_lint_fixes(text: &str, issues: &[PromptLintIssue]) -> String {
    let mut next = text.to_owned();
    for issue in issues {
        if issue.fixable {
            next = apply_lint_fix(&next, issue.code);
        }
    }
    next
}

pub fn lint_prompt(text: &str, ctx: &PromptLintContext) -> Vec<PromptLintIssue> {
    let mut issues: Vec<PromptLintIssue> = Vec::new();

    // 1. 括号配平
    let mut depth: i32 = 0;
    let mut unbalanced_at: Option<usize> = None;
    let mut chars = text.char_indices();
    while let Some((i, ch)) = chars.next() {
        if ch == '\\' {
            chars.next();
            continue;
        }
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
            if depth < 0 {
                unbalanced_at = Some(i);
                break;
            }
        }
    }
    if let Some(at) = unbalanced_at {
        issues.push(PromptLintIssue {
            code: "unbalanced_close",
            severity: LintSeverity::Error,
            message: "存在多余的右括号（未匹配到左括号）".to_owned(),
            start: at,
            end: at + 1,
            fixable: false,
        });
    } else if depth > 0 {
        let start = text.rfind('(').unwrap_or(0);
        let end = (start + 1).min(text.len());
        issues.push(PromptLintIssue {
            code: "unbalanced_open",
            severity: LintSeverity::Error,
            message: format!("有 {depth} 个左括号未闭合"),
            start,
            end,
            fixable: false,
        });
    }

    // 2/3. 括号内的权重语法与越界
    for group in scan_parenthesized(text) {
        let Some((word, weight)) = weight_from_group(&group.inner) else {
            continue;
        };
        if word.is_empty() {
            continue;
        }
        if weight.is_empty() {
            issues.push(PromptLintIssue {
                code: "empty_weight",
                severity: LintSeverity::Error,
                message: "权重为空：(...: ) 需要权重数值".to_owned(),
                start: group.start,
                end: group.end + 1,
                fixable: false,
            });
            continue;
        }
        if !is_numeric(&weight) {
            issues.push(PromptLintIssue {
                code: "bad_weight",
                severity: LintSeverity::Error,
                message: format!("权重不是合法数字：「{weight}」"),
                start: group.start,
                end: group.end + 1,
                fixable: false,
            });
            continue;
        }
        let value: f64 = weight.parse().unwrap_or(0.0);
        if value.abs() > 3.0 {
            issues.push(PromptLintIssue {
                code: "weight_out_of_range",
                severity: LintSeverity::Warning,
                message: format!("权重 {value} 超出常见范围（|w|>3，疑似手滑）"),
                start: group.start,
                end: group.end + 1,
                fixable: false,
            });
        }
    }

    // 4. 全角逗号（可修复）
    if let Some(idx) = text.find('，') {
        issues.push(PromptLintIssue {
            code: "full_width_comma",
            severity: LintSeverity::Warning,
            message: "检测到全角逗号，建议统一为半角".to_owned(),
            start: idx,
            end: idx + '，'.len_utf8(),
            fixable: true,
        });
    }

    // 5. 连续逗号 / 空 token（可修复）
    if let Some(m) = empty_segments_re().find(text) {
        let start = m.start();
        let end = text[start..]
            .chars()
            .next()
            .map(|c| start + c.len_utf8())
            .unwrap_or(start);
        issues.push(PromptLintIssue {
            code: "empty_segments",
            severity: LintSeverity::Info,
            message: "存在连续逗号或空片段".to_owned(),
            start,
            end,
            fixable: true,
        });
    }

    // 6. 词条重复（可修复）
    let mut seen: HashSet<String> = HashSet::new();
    let mut dups: Vec<String> = Vec::new();
    for tag in parse_prompt_tags(text) {
        let word = tag.word.trim().to_lowercase();
        if word.is_empty() {
            continue;
        }
        if !seen.insert(word.clone()) && !dups.contains(&word) {
            dups.push(word);
        }
    }
    if !dups.is_empty() {
        let preview = dups.iter().take(5).cloned().collect::<Vec<_>>().join("、");
        let suffix = if dups.len() > 5 { " 等" } else { "" };
        issues.push(PromptLintIssue {
            code: "duplicate_tokens",
            severity: LintSeverity::Info,
            message: format!("重复词条：{preview}{suffix}"),
            start: 0,
            end: 0,
            fixable: true,
        });
    }

    // 7. 未知 LoRA 引用（依赖上下文）
    if !ctx.lora_names.is_empty() {
        let known: HashSet<String> = ctx
            .lora_names
            .iter()
            .map(|name| normalize_model_name(name))
            .collect();
        for caps in lora_re().captures_iter(text) {
            let m = caps.get(0).expect("match");
            let name = caps.get(1).map(|c| c.as_str()).unwrap_or("").trim();
            if !known.contains(&normalize_model_name(name)) {
                issues.push(PromptLintIssue {
                    code: "unknown_lora",
                    severity: LintSeverity::Warning,
                    message: format!("引用了未知 LoRA：{name}"),
                    start: m.start(),
                    end: m.end(),
                    fixable: false,
                });
            }
        }
    }

    // 8. 未知通配符引用（依赖上下文）
    if !ctx.wildcard_names.is_empty() {
        let known: HashSet<&str> = ctx.wildcard_names.iter().map(String::as_str).collect();
        for caps in wildcard_re().captures_iter(text) {
            let m = caps.get(0).expect("match");
            let name = caps.get(1).map(|c| c.as_str()).unwrap_or("");
            if !known.contains(name) {
                issues.push(PromptLintIssue {
                    code: "unknown_wildcard",
                    severity: LintSeverity::Warning,
                    message: format!("引用了未知通配符：__{name}__"),
                    start: m.start(),
                    end: m.end(),
                    fixable: false,
                });
            }
        }
    }

    // 9. token 数估算
    let tokens = estimate_tokens(text);
    if tokens > TOKEN_WARN_THRESHOLD {
        issues.push(PromptLintIssue {
            code: "token_budget",
            severity: LintSeverity::Info,
            message: format!(
                "粗略估算约 {tokens} tokens，超过 {TOKEN_WARN_THRESHOLD}（建议精简或分批）"
            ),
            start: 0,
            end: 0,
            fixable: false,
        });
    }

    issues.sort_by_key(|issue| issue.severity);
    issues
}

/* ------------------------------------------------------------------ *
 * 动态提示词 / 通配符（对齐 `lib/dynamicPrompt.ts` / `wildcards.ts`）
 * ------------------------------------------------------------------ */

fn pick_one<'a>(options: &[&'a str], rng: &mut Mulberry32) -> &'a str {
    if options.is_empty() {
        return "";
    }
    let idx = (rng.next_f64() * options.len() as f64).floor() as usize;
    options[idx.min(options.len() - 1)]
}

/// 展开 `{a|b|c}` 随机多选（不支持嵌套；`\{` / `\}` 为字面量转义）。
pub fn resolve_choices(text: &str, rng: &mut Mulberry32) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let ch = text[i..].chars().next().expect("char");
        if ch == '\\' && i + 1 < text.len() {
            let next = text[i + 1..].chars().next().expect("char");
            out.push(next);
            i += 1 + next.len_utf8();
            continue;
        }
        if ch == '{' {
            if let Some(rel) = text[i + 1..].find('}') {
                let close = i + 1 + rel;
                let inner = &text[i + 1..close];
                let parts: Vec<&str> = inner.split('|').collect();
                if parts.len() >= 2 {
                    out.push_str(pick_one(&parts, rng));
                    i = close + 1;
                    continue;
                }
                out.push_str(&text[i..close + 1]);
                i = close + 1;
                continue;
            }
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 展开 `__name__` 通配符引用；名字缺失时保留原文。
pub fn resolve_wildcards(
    text: &str,
    rng: &mut Mulberry32,
    registry: &BTreeMap<String, Vec<String>>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for caps in wildcard_re().captures_iter(text) {
        let m = caps.get(0).expect("match");
        out.push_str(&text[last..m.start()]);
        let name = caps.get(1).map(|c| c.as_str()).unwrap_or("");
        match registry.get(name) {
            Some(list) if !list.is_empty() => {
                let idx = (rng.next_f64() * list.len() as f64).floor() as usize;
                out.push_str(&list[idx.min(list.len() - 1)]);
            }
            _ => out.push_str(m.as_str()),
        }
        last = m.end();
    }
    out.push_str(&text[last..]);
    out
}

/// 完整展开：先 `{...}` 多选，再 `__name__` 通配符；同 seed 同输入同词库必得同结果。
pub fn resolve_dynamic_prompt(
    text: &str,
    seed: &str,
    registry: &BTreeMap<String, Vec<String>>,
) -> String {
    if text.is_empty() {
        return text.to_owned();
    }
    let mut rng = Mulberry32::new(hash_seed(seed));
    let after_choices = resolve_choices(text, &mut rng);
    resolve_wildcards(&after_choices, &mut rng, registry)
}

/// 统计文本中的动态语法数量：`(choices, wildcards)`。
pub fn detect_dynamic_syntax(text: &str) -> (usize, usize) {
    let mut choices = 0usize;
    for caps in choice_re().captures_iter(text) {
        if caps
            .get(1)
            .map(|c| c.as_str().contains('|'))
            .unwrap_or(false)
        {
            choices += 1;
        }
    }
    let wildcards = wildcard_re().captures_iter(text).count();
    (choices, wildcards)
}

/// 解析通配符 txt：`#` 注释、空行忽略、逐行去重。
pub fn parse_wildcard_txt(content: &str) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if seen.insert(line.to_owned()) {
            out.push(line.to_owned());
        }
    }
    out
}

/* ------------------------------------------------------------------ *
 * 追加词条（对齐 `lib/promptAppend.ts`）与预设词包（`PromptEditorData.ts`）
 * ------------------------------------------------------------------ */

/// 追加词条到提示词：`dedupe=true` 时按逗号切分去重；全部重复时返回 `None`。
pub fn append_prompt(current: &str, text: &str, dedupe: bool) -> Option<String> {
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

pub struct PresetPack {
    pub id: &'static str,
    pub name: &'static str,
    pub terms: &'static [&'static str],
}

pub const POSITIVE_PRESET_PACKS: [PresetPack; 4] = [
    PresetPack {
        id: "portrait",
        name: "人物基础",
        terms: &[
            "masterpiece",
            "best quality",
            "1girl",
            "detailed face",
            "soft lighting",
        ],
    },
    PresetPack {
        id: "cinematic",
        name: "电影感",
        terms: &[
            "cinematic lighting",
            "dramatic shadows",
            "depth of field",
            "film grain",
            "high contrast",
        ],
    },
    PresetPack {
        id: "camera",
        name: "镜头语言",
        terms: &[
            "close-up",
            "85mm lens",
            "bokeh",
            "dynamic composition",
            "sharp focus",
        ],
    },
    PresetPack {
        id: "illustration",
        name: "插画细节",
        terms: &[
            "highly detailed",
            "clean lineart",
            "delicate texture",
            "rich colors",
            "beautiful composition",
        ],
    },
];

pub const NEGATIVE_PRESET_PACKS: [PresetPack; 4] = [
    PresetPack {
        id: "common",
        name: "通用负面",
        terms: &[
            "low quality",
            "worst quality",
            "blurry",
            "bad anatomy",
            "text",
            "watermark",
        ],
    },
    PresetPack {
        id: "handfix",
        name: "手部修正",
        terms: &[
            "bad hands",
            "extra fingers",
            "missing fingers",
            "mutated hands",
            "poorly drawn hands",
        ],
    },
    PresetPack {
        id: "facefix",
        name: "面部修正",
        terms: &[
            "deformed face",
            "bad eyes",
            "cross-eyed",
            "extra eyes",
            "poorly drawn face",
        ],
    },
    PresetPack {
        id: "artifact",
        name: "杂项瑕疵",
        terms: &[
            "jpeg artifacts",
            "cropped",
            "duplicate",
            "out of frame",
            "extra limbs",
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn words(tags: &[PromptTag]) -> Vec<&str> {
        tags.iter().map(|t| t.word.as_str()).collect()
    }

    fn weights(tags: &[PromptTag]) -> Vec<f64> {
        tags.iter().map(|t| t.weight).collect()
    }

    #[test]
    fn parse_prompt_tags_matches_typescript_cases() {
        let tags = parse_prompt_tags("a, b");
        assert_eq!(words(&tags), ["a", "b"]);
        assert_eq!(weights(&tags), [1.0, 1.0]);
        assert_eq!(adjust_weight_for_tag("a, b", &tags[0], 0.1), "(a:1.1), b");

        let tags = parse_prompt_tags("(a)");
        assert_eq!(weights(&tags), [1.1]);
        assert_eq!(adjust_weight_for_tag("(a)", &tags[0], 0.1), "(a:1.2)");

        let tags = parse_prompt_tags("(a:1.2)");
        assert_eq!(weights(&tags), [1.2]);
        assert_eq!(adjust_weight_for_tag("(a:1.2)", &tags[0], 0.1), "(a:1.3)");

        let tags = parse_prompt_tags("(a, b, c)");
        assert_eq!(words(&tags), ["a", "b", "c"]);
        assert_eq!(weights(&tags), [1.1, 1.1, 1.1]);
        assert_eq!(
            adjust_weight_for_tag("(a, b, c)", &tags[0], 0.1),
            "(a:1.2), (b:1.1), (c:1.1)"
        );

        let tags = parse_prompt_tags("(a, (b, c))");
        assert_eq!(words(&tags), ["a", "b", "c"]);
        assert_eq!(weights(&tags), [1.1, 1.21, 1.21]);
        assert_eq!(
            adjust_weight_for_tag("(a, (b, c))", &tags[1], 0.1),
            "(a:1.1), (b:1.31), (c:1.21)"
        );

        let tags = parse_prompt_tags("((a))");
        assert_eq!(weights(&tags), [1.21]);
        assert_eq!(adjust_weight_for_tag("((a))", &tags[0], 0.1), "(a:1.31)");

        let text = "{a|b, c}, d";
        let tags = parse_prompt_tags(text);
        assert_eq!(words(&tags), ["{a|b, c}", "d"]);
        assert!(tags[0].dynamic);
        assert!(!tags[1].dynamic);
        assert_eq!(adjust_weight_for_tag(text, &tags[0], 0.1), text);

        let text = "x, (a, b), y";
        let tags = parse_prompt_tags(text);
        assert_eq!(words(&tags), ["x", "a", "b", "y"]);
        assert_eq!(weights(&tags), [1.0, 1.1, 1.1, 1.0]);
        assert_eq!(
            adjust_weight_for_tag(text, &tags[1], 0.1),
            "x, (a:1.2), (b:1.1), y"
        );

        let text = "(a, b";
        let tags = parse_prompt_tags(text);
        assert_eq!(words(&tags), ["(a, b"]);
        assert!(tags[0].broken);
        assert_eq!(adjust_weight_for_tag(text, &tags[0], 0.1), text);

        let tags = parse_prompt_tags("a \\, b");
        assert_eq!(words(&tags), ["a \\, b"]);

        let mut text = "a".to_owned();
        for _ in 0..10 {
            let tag = parse_prompt_tags(&text)[0].clone();
            text = adjust_weight_for_tag(&text, &tag, 0.1);
        }
        assert_eq!(text, "(a:2)");
        assert_eq!(parse_prompt_tags(&text)[0].weight, 2.0);
    }

    #[test]
    fn parse_prompt_tags_real_world_cases() {
        let text = "(masterpiece, best quality, score_9, score_8), 1girl, long hair, blue eyes";
        let tags = parse_prompt_tags(text);
        assert_eq!(tags.len(), 7);
        assert_eq!(
            words(&tags),
            [
                "masterpiece",
                "best quality",
                "score_9",
                "score_8",
                "1girl",
                "long hair",
                "blue eyes"
            ]
        );
        assert_eq!(weights(&tags), [1.1, 1.1, 1.1, 1.1, 1.0, 1.0, 1.0]);
        assert_eq!(
            adjust_weight_for_tag(text, &tags[0], 0.1),
            "(masterpiece:1.2), (best quality:1.1), (score_9:1.1), (score_8:1.1), 1girl, long hair, blue eyes"
        );

        let text = "{face|face, detailed face}";
        let tags = parse_prompt_tags(text);
        assert_eq!(words(&tags), [text]);
        assert!(tags[0].dynamic);
        assert_eq!(adjust_weight_for_tag(text, &tags[0], 0.1), text);

        let text = "(a, b), (c, d)";
        let tags = parse_prompt_tags(text);
        assert_eq!(words(&tags), ["a", "b", "c", "d"]);
        assert_eq!(
            adjust_weight_for_tag(text, &tags[2], 0.1),
            "(a, b), (c:1.2), (d:1.1)"
        );

        assert!(parse_prompt_tags("").is_empty());
        assert!(parse_prompt_tags("   ").is_empty());
    }

    #[test]
    fn weight_adjustment_handles_selection_and_cursor() {
        let text = "masterpiece, (best quality:1.2), 1girl";
        let (next, start, end) = handle_prompt_weight_adjustment(text, 20, 20, 0.1).unwrap();
        assert_eq!(next, "masterpiece, (best quality:1.3), 1girl");
        assert_eq!((start, end), (13, 31));

        let (next, _, _) = handle_prompt_weight_adjustment("(a, b), c", 1, 1, 0.1).unwrap();
        assert_eq!(next, "(a:1.2), (b:1.1), c");

        let (next, start, end) = handle_prompt_weight_adjustment(text, 33, 38, 0.1).unwrap();
        assert_eq!(next, "masterpiece, (best quality:1.2), (1girl:1.1)");
        assert_eq!((start, end), (33, 44));

        assert!(handle_prompt_weight_adjustment("{a|b, c}, d", 3, 3, 0.1).is_none());
        assert!(handle_prompt_weight_adjustment("a, b", 2, 2, 0.1).is_none());
        assert_eq!(
            handle_prompt_weight_adjustment("a", 0, 0, 0.1).map(|r| r.0),
            Some("(a:1.1)".to_owned())
        );

        let text = "masterpiece, (best quality:1.1), 1girl";
        let tags = parse_prompt_tags(text);
        assert_eq!(
            adjust_weight_for_tag(text, &tags[1], -0.1),
            "masterpiece, best quality, 1girl"
        );
    }

    #[test]
    fn lint_reports_and_fixes_issues() {
        let ctx = PromptLintContext::default();
        let issues = lint_prompt("(a, b", &ctx);
        assert_eq!(issues[0].code, "unbalanced_open");
        assert_eq!(issues[0].severity, LintSeverity::Error);
        assert_eq!(issues[0].message, "有 1 个左括号未闭合");

        let issues = lint_prompt("a) b", &ctx);
        assert_eq!(issues[0].code, "unbalanced_close");
        assert_eq!(issues[0].start, 1);

        let issues = lint_prompt("(a: )", &ctx);
        assert_eq!(issues[0].code, "empty_weight");

        let issues = lint_prompt("(a:abc)", &ctx);
        assert_eq!(issues[0].code, "bad_weight");
        assert_eq!(issues[0].message, "权重不是合法数字：「abc」");

        let issues = lint_prompt("(a:4.5)", &ctx);
        assert_eq!(issues[0].code, "weight_out_of_range");
        assert_eq!(issues[0].severity, LintSeverity::Warning);

        let text = "a，b";
        let issues = lint_prompt(text, &ctx);
        assert!(issues
            .iter()
            .any(|i| i.code == "full_width_comma" && i.fixable));
        assert_eq!(apply_lint_fix(text, "full_width_comma"), "a, b");

        let text = "a, , , b";
        let issues = lint_prompt(text, &ctx);
        assert!(issues.iter().any(|i| i.code == "empty_segments"));
        assert_eq!(apply_lint_fix(text, "empty_segments"), "a, b");

        let text = "a, b, a";
        let issues = lint_prompt(text, &ctx);
        let dup = issues
            .iter()
            .find(|i| i.code == "duplicate_tokens")
            .unwrap();
        assert_eq!(dup.message, "重复词条：a");
        assert_eq!(apply_lint_fix(text, "duplicate_tokens"), "a, b");

        let text = "a, a, b, b, c, c, d, d, e, e, f, f";
        let issues = lint_prompt(text, &ctx);
        let dup = issues
            .iter()
            .find(|i| i.code == "duplicate_tokens")
            .unwrap();
        assert_eq!(dup.message, "重复词条：a、b、c、d、e 等");

        let ctx = PromptLintContext {
            lora_names: vec!["C:\\models\\MyLora.safetensors".to_owned()],
            wildcard_names: vec!["styles".to_owned()],
        };
        let issues = lint_prompt(
            "<lora:myLora:1>, <lora:other:0.5>, __styles__, __nope__",
            &ctx,
        );
        let lora: Vec<_> = issues.iter().filter(|i| i.code == "unknown_lora").collect();
        assert_eq!(lora.len(), 1);
        assert_eq!(lora[0].message, "引用了未知 LoRA：other");
        let wc: Vec<_> = issues
            .iter()
            .filter(|i| i.code == "unknown_wildcard")
            .collect();
        assert_eq!(wc.len(), 1);
        assert_eq!(wc[0].message, "引用了未知通配符：__nope__");

        let long = "word ".repeat(200);
        let issues = lint_prompt(&long, &PromptLintContext::default());
        assert!(issues.iter().any(|i| i.code == "token_budget"));

        let issues = lint_prompt("a, b", &PromptLintContext::default());
        assert!(issues.is_empty());
    }

    #[test]
    fn lint_sorts_by_severity() {
        let issues = lint_prompt("(a:4.5)，b, b", &PromptLintContext::default());
        let order: Vec<LintSeverity> = issues.iter().map(|i| i.severity).collect();
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(order, sorted);
        assert_eq!(order[0], LintSeverity::Warning);
    }

    #[test]
    fn dedupe_keeps_highest_weight_and_skips_groups() {
        assert_eq!(dedupe_prompt_tags("text, (text:1.4)"), "(text:1.4)");
        assert_eq!(dedupe_prompt_tags("(text:1.4), text"), "(text:1.4)");
        assert_eq!(dedupe_prompt_tags("a, b, a"), "a, b");
        assert_eq!(dedupe_prompt_tags("(a, b), a"), "(a, b)");
        assert_eq!(dedupe_prompt_tags("a, b"), "a, b");
        assert_eq!(cleanup_prompt_separators("a, , , b"), "a, b");
        assert_eq!(cleanup_prompt_separators(", a, b,"), "a, b");
        assert_eq!(cleanup_prompt_separators("，a，b，"), "a，b");
    }

    #[test]
    fn dynamic_prompt_expands_deterministically() {
        let mut registry = BTreeMap::new();
        registry.insert(
            "styles".to_owned(),
            vec!["oil painting".to_owned(), "watercolor".to_owned()],
        );
        let text = "{油画|水彩}, __styles__, __missing__";
        let a = resolve_dynamic_prompt(text, "42", &registry);
        let b = resolve_dynamic_prompt(text, "42", &registry);
        assert_eq!(a, b);
        assert!(a.ends_with(", __missing__"));
        assert!(a.starts_with("油画, ") || a.starts_with("水彩, "));
        assert!(a.contains("oil painting") || a.contains("watercolor"));

        assert_eq!(resolve_dynamic_prompt("", "1", &registry), "");
        assert_eq!(resolve_choices("{a|b}", &mut Mulberry32::new(1)).len(), 1);
        assert_eq!(resolve_choices("{a, b}", &mut Mulberry32::new(1)), "{a, b}");
        assert_eq!(
            resolve_choices("\\{a|b\\}", &mut Mulberry32::new(1)),
            "{a|b}"
        );
        assert_eq!(detect_dynamic_syntax("{a|b} {c} __styles__"), (1, 1));
        assert_eq!(
            parse_wildcard_txt("# c\n\n a \nb\na\n"),
            vec!["a".to_owned(), "b".to_owned()]
        );
    }

    #[test]
    fn import_export_round_trip() {
        let entries = vec![PromptEntry {
            id: "custom-1".to_owned(),
            source: String::new(),
            category: String::new(),
            subcategory: String::new(),
            scope: String::new(),
            text_en: "1girl".to_owned(),
            text_zh: "一个女孩".to_owned(),
            search_text: None,
        }];
        let portable = to_portable_entries(&entries);
        assert_eq!(portable[0].source, "本地文件");
        assert_eq!(portable[0].category, "未分类");
        assert_eq!(portable[0].scope, "default");
        let value = serde_json::to_value(&portable).unwrap();
        let imported = normalize_imported_entries(&value, 100).unwrap();
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].text_en, "1girl");
        assert_eq!(imported[0].text_zh, "一个女孩");
        assert!(imported[0].id.starts_with("custom-100-0-"));

        assert!(normalize_imported_entries(&json!({"a": 1}), 1).is_err());
        let imported = normalize_imported_entries(
            &json!([
                {"name": "旧格式", "text_en": "old"},
                {"text_en": "", "text_zh": ""},
                {"text_en": "x", "category": "c", "scope": "r18"}
            ]),
            7,
        )
        .unwrap();
        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].text_zh, "旧格式");
        assert_eq!(imported[1].category, "c");
        assert_eq!(imported[1].scope, "r18");

        let lines = parse_imported_lines("中文, english, 分类\n只有一列\n甲\t乙\n", 5, "本地文件");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text_zh, "中文");
        assert_eq!(lines[0].text_en, "english");
        assert_eq!(lines[0].category, "分类");
        assert_eq!(lines[1].category, "批量导入");
        assert_eq!(lines[1].source, "本地文件");

        let network = normalize_network_entries(&json!([{"text_en": "net"}]), 9).unwrap();
        assert_eq!(network[0].source, "网络导入");
        assert!(normalize_network_entries(&json!({}), 9).is_err());
    }

    #[test]
    fn translation_index_prefers_first_occurrence() {
        let entries = vec![
            PromptEntry {
                text_en: "1girl".to_owned(),
                text_zh: "一个女孩".to_owned(),
                ..Default::default()
            },
            PromptEntry {
                text_en: "1girl".to_owned(),
                text_zh: "别的".to_owned(),
                ..Default::default()
            },
            PromptEntry {
                text_en: "solo".to_owned(),
                text_zh: String::new(),
                ..Default::default()
            },
        ];
        let index = build_translation_index(&entries);
        let hit =
            lookup_translation(&index, &entries, " 1GIRL ", TranslationDirection::En2Zh).unwrap();
        assert_eq!(hit.text_zh, "一个女孩");
        let hit =
            lookup_translation(&index, &entries, "一个女孩", TranslationDirection::Zh2En).unwrap();
        assert_eq!(hit.text_en, "1girl");
        assert!(
            lookup_translation(&index, &entries, "solo", TranslationDirection::Zh2En).is_none()
        );
        assert!(
            lookup_translation(&index, &entries, "missing", TranslationDirection::En2Zh).is_none()
        );
    }

    #[test]
    fn append_prompt_dedupes_and_joins() {
        assert_eq!(append_prompt("", "a, b", false).as_deref(), Some("a, b"));
        assert_eq!(append_prompt("x", "a", false).as_deref(), Some("x, a"));
        assert_eq!(
            append_prompt("a, b", "b, c", true).as_deref(),
            Some("a, b, c")
        );
        assert_eq!(append_prompt("a, b", "A, b", true), None);
        assert_eq!(append_prompt("  ", " a ", false).as_deref(), Some(" a "));
    }

    #[test]
    fn token_estimate_and_model_name_normalization() {
        assert_eq!(estimate_tokens("a b, c d"), 6);
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(
            normalize_model_name("C:\\models\\MyLora.safetensors"),
            "mylora"
        );
        assert_eq!(normalize_model_name("sub/dir/other.PT"), "other");
        assert_eq!(normalize_model_name("plain"), "plain");
    }

    #[test]
    fn candidate_entry_uses_wheel_rules() {
        let entry = PromptEntry {
            text_en: "1girl".to_owned(),
            category: "人物".to_owned(),
            scope: "r18".to_owned(),
            ..Default::default()
        };
        assert!(!entry.is_candidate(false));
        assert!(entry.is_candidate(true));
        let multi = PromptEntry {
            text_en: "a, b".to_owned(),
            category: "人物".to_owned(),
            ..Default::default()
        };
        assert!(!multi.is_candidate(true));
    }
}
