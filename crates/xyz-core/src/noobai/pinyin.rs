//! 拼音首字母与角色别名（对齐 `internal/noobai/data.go` 的 `pinyinInitials` / `characterAliases`）。
//! 汉字首字母通过 GBK 编码区间映射（与 Go `simplifiedchinese.GBK` 编码器一致）。

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use super::pinyin_data::{CHARACTER_ALIASES, PINYIN_EXTRA};

static PINYIN_CACHE: OnceLock<Mutex<HashMap<char, &'static str>>> = OnceLock::new();

pub fn pinyin_char_initial(ch: char) -> &'static str {
    if let Some((_, initial)) = PINYIN_EXTRA.iter().find(|(c, _)| *c == ch) {
        return initial;
    }
    let cache = PINYIN_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(value) = cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&ch)
        .copied()
    {
        return value;
    }
    let initial = compute_initial(ch);
    cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(ch, initial);
    initial
}

fn compute_initial(ch: char) -> &'static str {
    let mut buf = [0u8; 4];
    let text = ch.encode_utf8(&mut buf);
    let (encoded, _, had_errors) = encoding_rs::GBK.encode(text);
    if had_errors {
        return "";
    }
    if encoded.len() == 1 {
        let b = encoded[0];
        if b.is_ascii_alphanumeric() {
            return ascii_initial(b.to_ascii_lowercase());
        }
        return "";
    }
    if encoded.len() >= 2 {
        let value = u32::from(encoded[0]) * 256 + u32::from(encoded[1]);
        return match value {
            0xB0A1..=0xB0C4 => "a",
            0xB0C5..=0xB2C0 => "b",
            0xB2C1..=0xB4ED => "c",
            0xB4EE..=0xB6E9 => "d",
            0xB6EA..=0xB7A1 => "e",
            0xB7A2..=0xB8C0 => "f",
            0xB8C1..=0xB9FD => "g",
            0xB9FE..=0xBBF6 => "h",
            0xBBF7..=0xBFA5 => "j",
            0xBFA6..=0xC0AB => "k",
            0xC0AC..=0xC2E7 => "l",
            0xC2E8..=0xC4C2 => "m",
            0xC4C3..=0xC5B5 => "n",
            0xC5B6..=0xC5BD => "o",
            0xC5BE..=0xC6D9 => "p",
            0xC6DA..=0xC8BA => "q",
            0xC8BB..=0xC8F5 => "r",
            0xC8F6..=0xCBF9 => "s",
            0xCBFA..=0xCDD9 => "t",
            0xCDDA..=0xCEF3 => "w",
            0xCEF4..=0xD1B8 => "x",
            0xD1B9..=0xD4D0 => "y",
            0xD4D1..=0xD7F9 => "z",
            _ => "",
        };
    }
    ""
}

fn ascii_initial(b: u8) -> &'static str {
    match b {
        b'a' => "a",
        b'b' => "b",
        b'c' => "c",
        b'd' => "d",
        b'e' => "e",
        b'f' => "f",
        b'g' => "g",
        b'h' => "h",
        b'i' => "i",
        b'j' => "j",
        b'k' => "k",
        b'l' => "l",
        b'm' => "m",
        b'n' => "n",
        b'o' => "o",
        b'p' => "p",
        b'q' => "q",
        b'r' => "r",
        b's' => "s",
        b't' => "t",
        b'u' => "u",
        b'v' => "v",
        b'w' => "w",
        b'x' => "x",
        b'y' => "y",
        b'z' => "z",
        b'0' => "0",
        b'1' => "1",
        b'2' => "2",
        b'3' => "3",
        b'4' => "4",
        b'5' => "5",
        b'6' => "6",
        b'7' => "7",
        b'8' => "8",
        b'9' => "9",
        _ => "",
    }
}

pub fn pinyin_initials(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        out.push_str(pinyin_char_initial(ch));
    }
    out
}

/// 对齐 `characterAliases`：按别名表匹配（tag 或中文名包含 pattern），去重排序。
pub fn character_aliases(tag: &str, zh: &str, norm_tag: impl Fn(&str) -> String) -> Vec<String> {
    let tag_lower = norm_tag(tag).to_lowercase();
    let zh_lower = norm_tag(zh).to_lowercase();
    let mut result: HashSet<String> = HashSet::new();
    for (pattern, aliases) in CHARACTER_ALIASES {
        let pat = norm_tag(pattern).to_lowercase();
        if !pat.is_empty()
            && (tag_lower.contains(&pat) || (!zh_lower.is_empty() && zh_lower.contains(&pat)))
        {
            for alias in *aliases {
                result.insert((*alias).to_owned());
            }
        }
    }
    let mut out: Vec<String> = result.into_iter().collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norm(value: &str) -> String {
        value
            .trim()
            .to_lowercase()
            .replace('_', " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn pinyin_initials_match_go() {
        let cases = [
            ("钟离", "zl"),
            ("飞霄", "fx"),
            ("初音未来", "cywl"),
            ("博丽灵梦", "bllm"),
            ("纳西妲", "nxd"),
            ("芙宁娜", "fnn"),
        ];
        for (name, want) in cases {
            assert_eq!(pinyin_initials(name), want, "{name}");
        }
    }

    #[test]
    fn aliases_match_go() {
        let aliases = character_aliases("zhongli", "钟离", norm);
        assert!(aliases.contains(&"帝君".to_owned()));
        assert!(aliases.contains(&"zl".to_owned()));
        let aliases = character_aliases("gilgamesh", "吉尔伽美什", norm);
        assert!(aliases.contains(&"金闪闪".to_owned()));
    }
}
