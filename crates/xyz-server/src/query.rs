//! 查询串解析（对齐 Go `r.URL.Query().Get`：`+` → 空格、百分号解码、同名取第一个）。

use axum::http::Uri;

pub fn query_get(uri: &Uri, key: &str) -> Option<String> {
    let query = uri.query()?;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if percent_decode_form(k) == key {
            return Some(percent_decode_form(v));
        }
    }
    None
}

fn percent_decode_form(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push(hi * 16 + lo);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri(raw: &str) -> Uri {
        raw.parse().unwrap()
    }

    #[test]
    fn parses_query_like_go() {
        assert_eq!(
            query_get(&uri("/x?path=C%3A%5Ctools%5Capp&x=1"), "path").as_deref(),
            Some(r"C:\tools\app")
        );
        assert_eq!(
            query_get(&uri("/x?a=hello+world"), "a").as_deref(),
            Some("hello world")
        );
        assert_eq!(query_get(&uri("/x?a=1&a=2"), "a").as_deref(), Some("1"));
        assert_eq!(query_get(&uri("/x?a=1"), "missing"), None);
        assert_eq!(query_get(&uri("/x"), "a"), None);
    }
}
