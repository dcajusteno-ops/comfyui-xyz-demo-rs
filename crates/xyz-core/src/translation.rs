//! 翻译（S2.21，对齐 `lib/translation.ts`）：设置模型、本地词典精确匹配、
//! MyMemory / 百度 / 阿里云 三个 provider 的请求构造与响应解析、签名（MD5 / HMAC-SHA1）。
//! 网络 I/O 由 `xyz-app` 的阻塞任务负责，这里只保留纯函数便于单测与对拍。

use base64::Engine as _;
use md5::{Digest as _, Md5};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::Sha1;

use crate::anima_library::encode_uri_component;
use crate::prompt::{
    build_translation_index, lookup_translation, PromptEntry, TranslationDirection,
};

pub const TRANSLATION_PROVIDERS: [(&str, &str); 3] = [
    ("mymemory", "MyMemory (免费)"),
    ("baidu", "百度翻译 (Baidu)"),
    ("aliyun", "阿里云翻译 (Alibaba)"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationSettings {
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baidu_app_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baidu_secret: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aliyun_access_key_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aliyun_access_key_secret: Option<String>,
}

fn default_provider() -> String {
    "mymemory".to_owned()
}

impl Default for TranslationSettings {
    fn default() -> Self {
        Self {
            provider: default_provider(),
            baidu_app_id: None,
            baidu_secret: None,
            aliyun_access_key_id: None,
            aliyun_access_key_secret: None,
        }
    }
}

impl TranslationSettings {
    pub fn provider_label(&self) -> &'static str {
        TRANSLATION_PROVIDERS
            .iter()
            .find(|(id, _)| *id == self.provider)
            .map(|(_, label)| *label)
            .unwrap_or("MyMemory (免费)")
    }

    pub fn normalized(mut self) -> Self {
        if !TRANSLATION_PROVIDERS
            .iter()
            .any(|(id, _)| *id == self.provider)
        {
            self.provider = default_provider();
        }
        self
    }
}

pub fn normalize_translation_settings(value: &Value) -> TranslationSettings {
    let mut settings =
        serde_json::from_value::<TranslationSettings>(value.clone()).unwrap_or_default();
    if settings.provider.trim().is_empty() {
        settings.provider = default_provider();
    }
    settings.normalized()
}

/* ------------------------------------------------------------------ *
 * 本地词典精确匹配
 * ------------------------------------------------------------------ */

/// 本地词典精确匹配：en2zh 取 `text_zh`，zh2en 取 `text_en`；命中但目标为空视为未命中。
pub fn local_translate(
    entries: &[PromptEntry],
    text: &str,
    direction: TranslationDirection,
) -> Option<String> {
    let index = build_translation_index(entries);
    local_translate_with_index(&index, entries, text, direction)
}

pub fn local_translate_with_index(
    index: &std::collections::HashMap<String, usize>,
    entries: &[PromptEntry],
    text: &str,
    direction: TranslationDirection,
) -> Option<String> {
    let entry = lookup_translation(index, entries, text, direction)?;
    match direction {
        TranslationDirection::En2Zh => {
            if entry.text_zh.is_empty() {
                None
            } else {
                Some(entry.text_zh.clone())
            }
        }
        TranslationDirection::Zh2En => {
            if entry.text_en.is_empty() {
                None
            } else {
                Some(entry.text_en.clone())
            }
        }
    }
}

/* ------------------------------------------------------------------ *
 * MyMemory
 * ------------------------------------------------------------------ */

pub fn mymemory_url(text: &str, direction: TranslationDirection) -> String {
    format!(
        "https://api.mymemory.translated.net/get?q={}&langpair={}",
        encode_uri_component(text),
        direction.langpair()
    )
}

pub fn parse_mymemory_response(value: &Value) -> Result<String, String> {
    let translated = value
        .pointer("/responseData/translatedText")
        .and_then(Value::as_str)
        .unwrap_or("");
    if translated.is_empty() {
        return Err("MyMemory API 返回格式错误或翻译失败".to_owned());
    }
    Ok(translated.to_owned())
}

/* ------------------------------------------------------------------ *
 * 百度翻译（MD5 签名；TS 用 JSONP，原生改为直连 GET + JSON 响应）
 * ------------------------------------------------------------------ */

pub fn md5_hex(input: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(input.as_bytes());
    format!("{:x}", hasher.finalize())
}

pub fn baidu_sign(app_id: &str, text: &str, salt: &str, secret: &str) -> String {
    md5_hex(&format!("{app_id}{text}{salt}{secret}"))
}

/// 百度翻译 GET 查询参数（顺序与 TS `url.searchParams.append` 一致）。
pub fn baidu_params(
    text: &str,
    app_id: &str,
    secret: &str,
    salt: &str,
    direction: TranslationDirection,
) -> Vec<(&'static str, String)> {
    let sign = baidu_sign(app_id, text, salt, secret);
    vec![
        ("q", text.to_owned()),
        ("from", direction.source_lang().to_owned()),
        ("to", direction.target_lang().to_owned()),
        ("appid", app_id.to_owned()),
        ("salt", salt.to_owned()),
        ("sign", sign),
    ]
}

fn json_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|v| v != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

pub fn parse_baidu_response(value: &Value) -> Result<String, String> {
    if json_truthy(value.get("error_code")) {
        let msg = value
            .get("error_msg")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                value
                    .get("error_code")
                    .map(|v| match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default()
            });
        return Err(format!("百度翻译错误: {msg}"));
    }
    if let Some(items) = value.get("trans_result").and_then(Value::as_array) {
        if !items.is_empty() {
            let joined = items
                .iter()
                .map(|item| match item.get("dst") {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Null) | None => String::new(),
                    Some(other) => other.to_string(),
                })
                .collect::<Vec<_>>()
                .join("\n");
            return Ok(joined);
        }
    }
    Err("百度翻译API返回格式异常".to_owned())
}

/// `application/x-www-form-urlencoded` 编码（对齐 `URLSearchParams.toString()`：空格 → `+`）。
pub fn form_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '*' | '-' | '.' | '_') {
            out.push(ch);
        } else if ch == ' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// 把参数列表编码成表单 / 查询串（保持插入顺序）。
pub fn form_body(params: &[(impl AsRef<str>, impl AsRef<str>)]) -> String {
    params
        .iter()
        .map(|(k, v)| format!("{}={}", form_encode(k.as_ref()), form_encode(v.as_ref())))
        .collect::<Vec<_>>()
        .join("&")
}

/// 百度翻译完整 GET URL（对齐 TS `url.toString()`）。
pub fn baidu_url(
    text: &str,
    app_id: &str,
    secret: &str,
    salt: &str,
    direction: TranslationDirection,
) -> String {
    let params = baidu_params(text, app_id, secret, salt, direction);
    format!(
        "https://api.fanyi.baidu.com/api/trans/vip/translate?{}",
        form_body(&params)
    )
}

/* ------------------------------------------------------------------ *
 * 阿里云翻译（HMAC-SHA1 签名；经本地 `/proxy/aliyun/` 反代）
 * ------------------------------------------------------------------ */

/// `encodeURIComponent` 后再把 `!'()*` 转成大写 `%XX`（阿里云 POP 签名要求的 RFC3986 编码）。
pub fn aliyun_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in encode_uri_component(value).chars() {
        match ch {
            '!' => out.push_str("%21"),
            '\'' => out.push_str("%27"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '*' => out.push_str("%2A"),
            other => out.push(other),
        }
    }
    out
}

pub fn hmac_sha1(key: &[u8], data: &[u8]) -> [u8; 20] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        let mut hasher = Sha1::new();
        hasher.update(key);
        let digest = hasher.finalize();
        block[..20].copy_from_slice(&digest);
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= block[i];
        opad[i] ^= block[i];
    }
    let mut inner = Sha1::new();
    inner.update(ipad);
    inner.update(data);
    let inner_digest = inner.finalize();
    let mut outer = Sha1::new();
    outer.update(opad);
    outer.update(inner_digest);
    let digest = outer.finalize();
    let mut out = [0u8; 20];
    out.copy_from_slice(&digest);
    out
}

pub fn hmac_sha1_base64(key: &[u8], data: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(hmac_sha1(key, data))
}

/// 待签名字符串：按 key 排序拼 `k=v&...` 后再整体编码，前缀 `POST&%2F&`。
pub fn aliyun_string_to_sign(params: &[(String, String)]) -> String {
    let mut sorted: Vec<&(String, String)> = params.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let joined = sorted
        .iter()
        .map(|(k, v)| format!("{}={}", aliyun_encode(k), aliyun_encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    format!("POST&%2F&{}", aliyun_encode(&joined))
}

pub fn aliyun_signature(params: &[(String, String)], secret: &str) -> String {
    let string_to_sign = aliyun_string_to_sign(params);
    hmac_sha1_base64(format!("{secret}&").as_bytes(), string_to_sign.as_bytes())
}

/// 阿里云翻译表单参数（不含 Signature；调用方用 `aliyun_signature` 算出后追加）。
pub fn aliyun_base_params(
    text: &str,
    access_key_id: &str,
    direction: TranslationDirection,
    timestamp: &str,
    nonce: &str,
) -> Vec<(String, String)> {
    vec![
        ("Action".to_owned(), "TranslateGeneral".to_owned()),
        ("Format".to_owned(), "JSON".to_owned()),
        ("Version".to_owned(), "2018-10-12".to_owned()),
        ("SignatureMethod".to_owned(), "HMAC-SHA1".to_owned()),
        ("SignatureNonce".to_owned(), nonce.to_owned()),
        ("SignatureVersion".to_owned(), "1.0".to_owned()),
        ("AccessKeyId".to_owned(), access_key_id.to_owned()),
        ("Timestamp".to_owned(), timestamp.to_owned()),
        (
            "SourceLanguage".to_owned(),
            direction.source_lang().to_owned(),
        ),
        (
            "TargetLanguage".to_owned(),
            direction.target_lang().to_owned(),
        ),
        ("FormatType".to_owned(), "text".to_owned()),
        ("SourceText".to_owned(), text.to_owned()),
    ]
}

/// 完整表单参数：基础参数 + 末尾追加 `Signature`（与 TS 对象插入顺序一致）。
pub fn aliyun_params(
    text: &str,
    access_key_id: &str,
    access_key_secret: &str,
    direction: TranslationDirection,
    timestamp: &str,
    nonce: &str,
) -> Vec<(String, String)> {
    let mut params = aliyun_base_params(text, access_key_id, direction, timestamp, nonce);
    let signature = aliyun_signature(&params, access_key_secret);
    params.push(("Signature".to_owned(), signature));
    params
}

pub fn parse_aliyun_response(value: &Value) -> Result<String, String> {
    if let Some(code) = value.get("Code") {
        let is_ok = match code {
            Value::String(s) => s == "200",
            Value::Number(n) => n.as_i64() == Some(200),
            _ => false,
        };
        if json_truthy(Some(code)) && !is_ok {
            let message = value
                .get("Message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            return Err(format!("阿里云翻译错误: {message}"));
        }
    }
    if let Some(translated) = value.pointer("/Data/Translated").and_then(Value::as_str) {
        if !translated.is_empty() {
            return Ok(translated.to_owned());
        }
    }
    Err("阿里云翻译API返回格式异常".to_owned())
}

/* ------------------------------------------------------------------ *
 * 结果收尾与错误包装
 * ------------------------------------------------------------------ */

/// zh2en 的 provider 结果统一转小写（本地词典命中不转，与 TS 一致）。
pub fn finalize_translation(result: &str, direction: TranslationDirection) -> String {
    match direction {
        TranslationDirection::Zh2En => result.to_lowercase(),
        TranslationDirection::En2Zh => result.to_owned(),
    }
}

pub fn translate_error(provider: &str, message: &str) -> String {
    format!("翻译失败 ({provider}): {message}")
}

/// 当前 UTC 时间的 ISO8601 毫秒串（对齐 JS `new Date().toISOString()`）。
pub fn iso_timestamp_now() -> String {
    let now = time::OffsetDateTime::now_utc();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
        now.millisecond()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_is_mymemory() {
        let settings = TranslationSettings::default();
        assert_eq!(settings.provider, "mymemory");
        assert_eq!(settings.provider_label(), "MyMemory (免费)");
        assert!(settings.baidu_app_id.is_none());
    }

    #[test]
    fn normalize_reads_camel_case_and_falls_back() {
        let value = json!({
            "provider": "baidu",
            "baiduAppId": "app",
            "baiduSecret": "secret"
        });
        let settings = normalize_translation_settings(&value);
        assert_eq!(settings.provider, "baidu");
        assert_eq!(settings.baidu_app_id.as_deref(), Some("app"));
        assert_eq!(settings.baidu_secret.as_deref(), Some("secret"));
        assert_eq!(settings.provider_label(), "百度翻译 (Baidu)");

        let bogus = normalize_translation_settings(&json!({"provider": "unknown"}));
        assert_eq!(bogus.provider, "mymemory");
        let empty = normalize_translation_settings(&json!(null));
        assert_eq!(empty.provider, "mymemory");
    }

    #[test]
    fn local_dictionary_hits_before_provider() {
        let entries = vec![
            PromptEntry {
                text_en: "1girl".to_owned(),
                text_zh: "一个女孩".to_owned(),
                ..Default::default()
            },
            PromptEntry {
                text_en: "solo".to_owned(),
                text_zh: String::new(),
                ..Default::default()
            },
        ];
        assert_eq!(
            local_translate(&entries, " 1GIRL ", TranslationDirection::En2Zh).as_deref(),
            Some("一个女孩")
        );
        assert_eq!(
            local_translate(&entries, "一个女孩", TranslationDirection::Zh2En).as_deref(),
            Some("1girl")
        );
        assert!(local_translate(&entries, "solo", TranslationDirection::En2Zh).is_none());
        assert!(local_translate(&entries, "unknown", TranslationDirection::En2Zh).is_none());
    }

    #[test]
    fn mymemory_url_and_response() {
        assert_eq!(
            mymemory_url("你好 世界", TranslationDirection::Zh2En),
            "https://api.mymemory.translated.net/get?q=%E4%BD%A0%E5%A5%BD%20%E4%B8%96%E7%95%8C&langpair=zh|en"
        );
        assert_eq!(
            mymemory_url("1girl", TranslationDirection::En2Zh),
            "https://api.mymemory.translated.net/get?q=1girl&langpair=en|zh"
        );
        let ok = json!({"responseData": {"translatedText": "hello world"}});
        assert_eq!(parse_mymemory_response(&ok).unwrap(), "hello world");
        assert!(parse_mymemory_response(&json!({"responseData": {}})).is_err());
        assert!(parse_mymemory_response(&json!({})).is_err());
    }

    #[test]
    fn baidu_sign_and_response() {
        assert_eq!(
            md5_hex("app123text456secret"),
            "7528671b1725cdce3d67bc12d09ceb98"
        );
        assert_eq!(
            baidu_sign("app123", "text", "456", "secret"),
            "7528671b1725cdce3d67bc12d09ceb98"
        );
        let params = baidu_params("你好", "app", "sec", "42", TranslationDirection::Zh2En);
        let keys: Vec<&str> = params.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, ["q", "from", "to", "appid", "salt", "sign"]);
        assert_eq!(params[1].1, "zh");
        assert_eq!(params[2].1, "en");
        assert_eq!(params[5].1, baidu_sign("app", "你好", "42", "sec"));

        let ok = json!({"trans_result": [{"dst": "hello"}, {"dst": "world"}]});
        assert_eq!(parse_baidu_response(&ok).unwrap(), "hello\nworld");
        let err = json!({"error_code": "52003", "error_msg": "UNAUTHORIZED USER"});
        assert_eq!(
            parse_baidu_response(&err).unwrap_err(),
            "百度翻译错误: UNAUTHORIZED USER"
        );
        let err = json!({"error_code": "54001"});
        assert_eq!(
            parse_baidu_response(&err).unwrap_err(),
            "百度翻译错误: 54001"
        );
        assert!(parse_baidu_response(&json!({"trans_result": []})).is_err());
    }

    #[test]
    fn aliyun_signature_matches_reference() {
        assert_eq!(
            aliyun_encode("a b!'()*~-_.你好"),
            "a%20b%21%27%28%29%2A~-_.%E4%BD%A0%E5%A5%BD"
        );
        let params = aliyun_base_params(
            "你好，世界!",
            "testid",
            TranslationDirection::Zh2En,
            "2026-12-27T10:00:00.000Z",
            "123456",
        );
        let sts = aliyun_string_to_sign(&params);
        assert_eq!(
            sts,
            "POST&%2F&AccessKeyId%3Dtestid%26Action%3DTranslateGeneral%26Format%3DJSON%26FormatType%3Dtext%26SignatureMethod%3DHMAC-SHA1%26SignatureNonce%3D123456%26SignatureVersion%3D1.0%26SourceLanguage%3Dzh%26SourceText%3D%25E4%25BD%25A0%25E5%25A5%25BD%25EF%25BC%258C%25E4%25B8%2596%25E7%2595%258C%2521%26TargetLanguage%3Den%26Timestamp%3D2026-12-27T10%253A00%253A00.000Z%26Version%3D2018-10-12"
        );
        assert_eq!(
            aliyun_signature(&params, "testsecret"),
            "BG8qpPVA0V9hbziJ6zRzc+YN7XI="
        );
        let full = aliyun_params(
            "你好，世界!",
            "testid",
            "testsecret",
            TranslationDirection::Zh2En,
            "2026-12-27T10:00:00.000Z",
            "123456",
        );
        assert_eq!(full.last().unwrap().0, "Signature");
        assert_eq!(full.last().unwrap().1, "BG8qpPVA0V9hbziJ6zRzc+YN7XI=");

        let ok = json!({"Code": "200", "Data": {"Translated": "hello world"}});
        assert_eq!(parse_aliyun_response(&ok).unwrap(), "hello world");
        let ok = json!({"Data": {"Translated": "hello"}});
        assert_eq!(parse_aliyun_response(&ok).unwrap(), "hello");
        let err = json!({"Code": "InvalidAccessKeyId.NotFound", "Message": "bad key"});
        assert_eq!(
            parse_aliyun_response(&err).unwrap_err(),
            "阿里云翻译错误: bad key"
        );
        assert!(parse_aliyun_response(&json!({"Data": {}})).is_err());
    }

    #[test]
    fn form_encoding_matches_url_search_params() {
        assert_eq!(
            form_encode("a b!'()*~-_.你好"),
            "a+b%21%27%28%29*%7E-_.%E4%BD%A0%E5%A5%BD"
        );
        let params = vec![("q", "你好 世界"), ("from", "zh")];
        assert_eq!(
            form_body(&params),
            "q=%E4%BD%A0%E5%A5%BD+%E4%B8%96%E7%95%8C&from=zh"
        );
        let url = baidu_url("你好", "app", "sec", "42", TranslationDirection::Zh2En);
        assert!(url.starts_with("https://api.fanyi.baidu.com/api/trans/vip/translate?q=%E4%BD%A0%E5%A5%BD&from=zh&to=en&appid=app&salt=42&sign="));
    }

    #[test]
    fn finalize_lowercases_only_zh2en() {
        assert_eq!(
            finalize_translation("Hello World", TranslationDirection::Zh2En),
            "hello world"
        );
        assert_eq!(
            finalize_translation("Hello World", TranslationDirection::En2Zh),
            "Hello World"
        );
        assert_eq!(translate_error("baidu", "boom"), "翻译失败 (baidu): boom");
        let stamp = iso_timestamp_now();
        assert!(stamp.ends_with('Z'));
        assert_eq!(stamp.len(), 24);
        assert_eq!(&stamp[4..5], "-");
        assert_eq!(&stamp[10..11], "T");
    }

    #[test]
    fn serializes_camel_case() {
        let settings = TranslationSettings {
            provider: "aliyun".to_owned(),
            aliyun_access_key_id: Some("id".to_owned()),
            ..Default::default()
        };
        let value = serde_json::to_value(&settings).unwrap();
        assert_eq!(value["provider"], "aliyun");
        assert_eq!(value["aliyunAccessKeyId"], "id");
        assert!(value.get("baiduAppId").is_none());
    }
}
