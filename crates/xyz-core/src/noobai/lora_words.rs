//! 从 safetensors 表头读取 LoRA 触发词（对齐 `internal/noobai/lora_words.go`）。

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::Read;

use serde::Deserialize;

use super::lora::clean_trigger_words;

static COMMON_LORA_TAGS: [&str; 29] = [
    "1girl",
    "1boy",
    "2girls",
    "2boys",
    "solo",
    "multiple girls",
    "multiple boys",
    "long hair",
    "short hair",
    "black hair",
    "blonde hair",
    "brown hair",
    "white hair",
    "blue eyes",
    "red eyes",
    "green eyes",
    "looking at viewer",
    "upper body",
    "full body",
    "cowboy shot",
    "simple background",
    "white background",
    "grey background",
    "best quality",
    "masterpiece",
    "absurdres",
    "highres",
    "high quality",
    "detailed",
];

fn is_common_tag(tag: &str) -> bool {
    COMMON_LORA_TAGS.contains(&tag)
}

pub fn read_safetensors_trigger_words(path: &str) -> Result<Vec<String>, String> {
    let mut file = File::open(path).map_err(|err| format!("读取失败：{err}"))?;
    let mut size_bytes = [0u8; 8];
    file.read_exact(&mut size_bytes)
        .map_err(|_| "不是有效的 safetensors 文件".to_owned())?;
    let size = u64::from_le_bytes(size_bytes);
    if size == 0 || size > 32 << 20 {
        return Err("表头长度异常".to_owned());
    }
    let mut buf = vec![0u8; size as usize];
    file.read_exact(&mut buf)
        .map_err(|_| "表头读取不完整".to_owned())?;
    let head: Head = serde_json::from_slice(&buf).map_err(|_| "表头不是合法 JSON".to_owned())?;
    Ok(trigger_words_from_metadata(head.metadata.as_ref()).unwrap_or_default())
}

#[derive(Deserialize)]
struct Head {
    #[serde(default, rename = "__metadata__")]
    metadata: Option<HashMap<String, String>>,
}

/// 对齐 Go `triggerWordsFromMetadata`：返回 `None` 表示没有可用触发词（Go nil）。
pub fn trigger_words_from_metadata(meta: Option<&HashMap<String, String>>) -> Option<Vec<String>> {
    let meta = meta?;
    if meta.is_empty() {
        return None;
    }
    for key in ["ss_trained_words", "ss_tagger_tags"] {
        if let Some(raw) = meta.get(key) {
            let raw = raw.trim();
            if !raw.is_empty() {
                let words = clean_trigger_words(&[raw.to_owned()]);
                if !words.is_empty() {
                    return Some(words);
                }
            }
        }
    }
    if let Some(raw) = meta.get("ss_tag_frequency") {
        let raw = raw.trim();
        if !raw.is_empty() {
            if let Ok(groups) = serde_json::from_str::<BTreeMap<String, BTreeMap<String, f64>>>(raw)
            {
                let words = top_frequency_words(&groups);
                if !words.is_empty() {
                    return Some(words);
                }
            }
        }
    }
    if let Some(title) = meta.get("modelspec.title") {
        let title = title.trim();
        if !title.is_empty() {
            return Some(vec![title.to_owned()]);
        }
    }
    None
}

/// 取「出现在每一张训练图上」且不是通用描述的词（最多 6 个，按字典序）。
pub fn top_frequency_words(groups: &BTreeMap<String, BTreeMap<String, f64>>) -> Vec<String> {
    let mut best: Option<&BTreeMap<String, f64>> = None;
    let mut total = 0.0f64;
    for tags in groups.values() {
        let sum: f64 = tags.values().sum();
        if sum > total {
            total = sum;
            best = Some(tags);
        }
    }
    let Some(best) = best else {
        return Vec::new();
    };
    if total == 0.0 {
        return Vec::new();
    }
    let mut max = 0.0f64;
    for count in best.values() {
        if *count > max {
            max = *count;
        }
    }
    let mut words: Vec<String> = Vec::new();
    for (tag, count) in best {
        if *count < max {
            continue;
        }
        let clean = tag.trim();
        if clean.is_empty() || is_common_tag(&clean.to_lowercase()) {
            continue;
        }
        words.push(clean.to_owned());
    }
    words.sort();
    if words.len() > 6 {
        words.truncate(6);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn trigger_words_from_metadata_matches_go() {
        let freq = r#"{"1_zkz": {"ashima \\(roro046\\)": 52, "1girl": 52, "solo": 40, "long hair": 46, "green eyes": 15}}"#;
        let got = trigger_words_from_metadata(Some(&meta(&[("ss_tag_frequency", freq)]))).unwrap();
        assert_eq!(got, vec!["ashima \\(roro046\\)"]);

        let got = trigger_words_from_metadata(Some(&meta(&[
            ("ss_trained_words", "styleA, styleB, styleA"),
            ("ss_tag_frequency", freq),
            ("modelspec.title", "ignored"),
        ])))
        .unwrap();
        assert_eq!(got, vec!["styleA", "styleB"]);

        let got =
            trigger_words_from_metadata(Some(&meta(&[("modelspec.title", "ashima")]))).unwrap();
        assert_eq!(got, vec!["ashima"]);

        assert!(trigger_words_from_metadata(None).is_none());
    }
}
