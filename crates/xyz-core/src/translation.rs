//! 翻译设置（对齐 `lib/translation.ts` 的 `TranslationSettings` / `defaultTranslationSettings`）。
//! S2.21 会在此模块补齐 MyMemory / 百度 / 阿里云 翻译调用与本地词典。

use serde::{Deserialize, Serialize};
use serde_json::Value;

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
