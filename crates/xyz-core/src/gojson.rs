//! Go `encoding/json` 兼容辅助：float64 输出（整数不带 `.0`）、HTML 字符转义（`<` `>` `&` → `\u003c` 等）。

use serde::Serializer;
use serde_json::{Number, Value};

/// 对齐 Go `encoding/json` 的 float64 文本：整数值输出为整数（`1` 而非 `1.0`），其余用最短往返表示。
pub fn go_float_string(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// serde `serialize_with`：按 Go 风格输出 float64。
pub mod go_float {
    use super::*;

    pub fn serialize<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
        if value.is_finite() && value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
            serializer.serialize_i64(*value as i64)
        } else {
            serializer.serialize_f64(*value)
        }
    }
}

/// 把 f64 转成 Go 风格的 `serde_json::Value`（整数用 i64，其余用 f64）。
pub fn go_number_value(value: f64) -> Value {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        Value::Number(Number::from(value as i64))
    } else {
        Number::from_f64(value)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// 对齐 Go `json.Encoder` 默认的 HTML 转义：字符串内的 `<` `>` `&` 与 U+2028/U+2029 转成 `\uXXXX`。
/// 输入必须是合法 JSON 文本（结构字符不会出现在字符串外）。
pub fn escape_html_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut escaped = false;
    for ch in text.chars() {
        if in_string {
            if escaped {
                escaped = false;
                out.push(ch);
                continue;
            }
            match ch {
                '\\' => {
                    escaped = true;
                    out.push(ch);
                }
                '"' => {
                    in_string = false;
                    out.push(ch);
                }
                '<' => out.push_str("\\u003c"),
                '>' => out.push_str("\\u003e"),
                '&' => out.push_str("\\u0026"),
                '\u{2028}' => out.push_str("\\u2028"),
                '\u{2029}' => out.push_str("\\u2029"),
                other => out.push(other),
            }
        } else {
            if ch == '"' {
                in_string = true;
            }
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_string_matches_go() {
        assert_eq!(go_float_string(0.0), "0");
        assert_eq!(go_float_string(1.0), "1");
        assert_eq!(go_float_string(0.6), "0.6");
        assert_eq!(go_float_string(5.5), "5.5");
        assert_eq!(go_float_string(-2.0), "-2");
    }

    #[test]
    fn escapes_html_inside_strings_only() {
        let raw = r#"{"a":"<b>&c","n":1}"#;
        assert_eq!(
            escape_html_json(raw),
            r#"{"a":"\u003cb\u003e\u0026c","n":1}"#
        );
        assert_eq!(
            escape_html_json(r#"{"a":"x\"<y"}"#),
            r#"{"a":"x\"\u003cy"}"#
        );
    }
}
