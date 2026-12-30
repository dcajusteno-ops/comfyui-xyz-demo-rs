//! S3.8 NoobAI 抽取页签：原生实现完整 NoobAI 页面（对齐 `assets/noobai/*` 的
//! 顶栏 / 五个页签 / 右栏结果台 / 生成台 / 词库字典抽屉 / 生图设置 / LoRA 选择器 / 灯箱）。
//!
//! 数据走 NoobAI 服务（`xyz-server::noobai`，127.0.0.1:9135–9145）的 `/api/*` 接口，
//! 与网页版共用同一份 `data/noobai-*.json`。

use std::collections::{HashMap, HashSet};

use egui::{
    Align, Align2, Color32, Context, CornerRadius, Id, Layout, Rect, Sense, Stroke, Ui, Vec2,
};
use serde_json::{json, Map, Value};
use xyz_core::anima_library::encode_uri_component;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button_sized, ellipsize, rounded_image, rounded_rect, text_area, text_width, ButtonKind,
    ButtonSize, ToastKind, UiCtx,
};

use crate::state::{AppEvent, AppState};

pub mod modals;
pub mod tabs;

pub const NOOBAI_FALLBACK_URL: &str = "http://127.0.0.1:9135/";
pub const SEED_MAX: i64 = 2_147_483_000;
pub const LEVELS: [&str; 6] = [
    "sfw",
    "suggestive",
    "explicit",
    "hardcore",
    "extreme",
    "any",
];
pub const LEVEL_LABELS: [&str; 6] = ["全年龄", "暗示", "成人", "硬核", "极限", "不限"];
pub const TABS: [(&str, &str, &str); 5] = [
    ("chars", "角色", "UserRound"),
    ("artists", "画师", "Palette"),
    ("scene", "场景服装", "Shirt"),
    ("detail", "细节", "SlidersHorizontal"),
    ("assemble", "拼装", "Layers"),
];

pub fn level_num(level: &str) -> i64 {
    match level {
        "sfw" => 0,
        "suggestive" => 1,
        "explicit" => 2,
        "hardcore" => 3,
        "extreme" => 4,
        "any" => 99,
        _ => 0,
    }
}

pub fn level_label(level: &str) -> &'static str {
    match level {
        "sfw" => "全年龄",
        "suggestive" => "暗示",
        "explicit" => "成人",
        "hardcore" => "硬核",
        "extreme" => "极限",
        "any" => "不限",
        _ => "—",
    }
}

pub fn level_label_by_index(index: i64) -> &'static str {
    LEVELS
        .get(index.max(0) as usize)
        .map(|lv| level_label(lv))
        .unwrap_or("—")
}

pub struct NoobaiState {
    pub url: Option<String>,
    pub loading: bool,
    pub loaded: bool,
    pub error: Option<String>,

    // 服务端快照
    pub data_loaded: bool,
    pub data_loading: bool,
    pub data_error: Option<String>,
    pub pools: Value,
    pub characters: Value,
    pub artists: Value,
    pub outfits: Value,
    pub scenes: Value,
    pub server_state: Value,
    pub settings: Map<String, Value>,
    pub settings_dirty: bool,
    pub settings_flush_at: f64,
    pub prefs: Value,
    pub prefs_dirty: bool,
    pub prefs_flush_at: f64,
    pub weights: Value,

    // 视图状态
    pub tab: String,
    pub sub_scene: String,
    pub sub_detail: String,
    pub pose_view: String,
    pub chars_query: String,
    pub chars_work: String,
    pub chars_gender: String,
    pub chars_only_fav: bool,
    pub chars_shown: usize,
    pub chars_results: Option<Vec<Value>>,
    pub chars_index_total: usize,
    pub chars_loading: bool,
    pub chars_seq: u64,
    pub artists_scope: String,
    pub artists_query: String,
    pub artists_style: String,
    pub artists_sort: String,
    pub artists_only_fav: bool,
    pub artists_shown: usize,
    pub artists_results: Option<Vec<Value>>,
    pub artists_index_total: usize,
    pub artists_loading: bool,
    pub outfits_query: String,
    pub outfits_cat: String,
    pub outfits_only_fav: bool,
    pub outfits_shown: usize,
    pub scenes_query: String,
    pub scenes_group: String,
    pub scenes_level: String,
    pub scenes_only_fav: bool,
    pub scenes_shown: usize,
    pub detail_field_query: String,
    pub detail_open: HashSet<String>,
    pub pose_picked: Vec<String>,
    pub assemble_main: String,
    pub assemble_supplement: String,
    pub assemble_mode: String,
    pub assemble_level: String,
    pub assemble_result: String,
    pub assemble_busy: bool,

    // 结果台
    pub last: Option<Value>,
    pub status: String,
    pub status_error: bool,
    pub stale: bool,
    pub busy: bool,
    pub last_auto_negative: String,
    pub manual_negative: String,
    pub manual_negative_draft: String,
    pub right_collapsed: bool,
    pub checks_open: bool,
    pub neg_open: bool,
    pub cn_open: bool,

    // 词库字典抽屉
    pub dict_open: bool,
    pub dict_query: String,
    pub dict_sec: String,
    pub dict_level: String,
    pub dict_shown: usize,

    // 生图
    pub gen_settings: Option<Value>,
    pub gen_options: Option<Value>,
    pub gen_options_error: String,
    pub gen_job: Option<Value>,
    pub gen_loras: Option<Vec<Value>>,
    pub gen_loras_error: String,
    pub gen_lora_words: HashMap<String, Vec<String>>,
    pub gen_lora_words_pending: HashSet<String>,
    pub gen_draft: Option<Value>,
    pub gen_settings_open: bool,
    pub gen_picker_open: bool,
    pub gen_picker_query: String,
    pub gen_picker_base: String,
    pub gen_picker_folder: String,
    pub gen_picker_shown: usize,
    pub gen_picker_selected: Vec<String>,
    pub gen_poll_at: f64,
    pub gen_last_prompt_key: String,
    pub gen_lightbox: Option<usize>,
    pub gen_trigger_drafts: HashMap<String, String>,
    pub gen_loaded: bool,
    pub gen_loading: bool,
    pub gen_meta_loaded: bool,
    pub gen_meta_loading: bool,
    pub gen_busy: bool,
    pub artist_hover: Option<String>,
}

impl Default for NoobaiState {
    fn default() -> Self {
        Self {
            url: None,
            loading: false,
            loaded: false,
            error: None,
            data_loaded: false,
            data_loading: false,
            data_error: None,
            pools: Value::Null,
            characters: Value::Null,
            artists: Value::Null,
            outfits: Value::Null,
            scenes: Value::Null,
            server_state: json!({}),
            settings: Map::new(),
            settings_dirty: false,
            settings_flush_at: 0.0,
            prefs: json!({}),
            prefs_dirty: false,
            prefs_flush_at: 0.0,
            weights: json!({"sections": {}, "fields": {}, "options": {}}),
            tab: "chars".to_owned(),
            sub_scene: "scenes".to_owned(),
            sub_detail: "pose".to_owned(),
            pose_view: "tags".to_owned(),
            chars_query: String::new(),
            chars_work: String::new(),
            chars_gender: String::new(),
            chars_only_fav: false,
            chars_shown: 60,
            chars_results: None,
            chars_index_total: 0,
            chars_loading: false,
            chars_seq: 0,
            artists_scope: "curated".to_owned(),
            artists_query: String::new(),
            artists_style: String::new(),
            artists_sort: "hot".to_owned(),
            artists_only_fav: false,
            artists_shown: 60,
            artists_results: None,
            artists_index_total: 0,
            artists_loading: false,
            outfits_query: String::new(),
            outfits_cat: String::new(),
            outfits_only_fav: false,
            outfits_shown: 48,
            scenes_query: String::new(),
            scenes_group: String::new(),
            scenes_level: "all".to_owned(),
            scenes_only_fav: false,
            scenes_shown: 48,
            detail_field_query: String::new(),
            detail_open: HashSet::new(),
            pose_picked: Vec::new(),
            assemble_main: String::new(),
            assemble_supplement: String::new(),
            assemble_mode: "合并去重".to_owned(),
            assemble_level: "不限".to_owned(),
            assemble_result: String::new(),
            assemble_busy: false,
            last: None,
            status: "点「抽一次」生成一条提示词".to_owned(),
            status_error: false,
            stale: false,
            busy: false,
            last_auto_negative: String::new(),
            manual_negative: String::new(),
            manual_negative_draft: String::new(),
            right_collapsed: false,
            checks_open: false,
            neg_open: false,
            cn_open: false,
            dict_open: false,
            dict_query: String::new(),
            dict_sec: String::new(),
            dict_level: "all".to_owned(),
            dict_shown: 60,
            gen_settings: None,
            gen_options: None,
            gen_options_error: String::new(),
            gen_job: None,
            gen_loras: None,
            gen_loras_error: String::new(),
            gen_lora_words: HashMap::new(),
            gen_lora_words_pending: HashSet::new(),
            gen_draft: None,
            gen_settings_open: false,
            gen_picker_open: false,
            gen_picker_query: String::new(),
            gen_picker_base: String::new(),
            gen_picker_folder: String::new(),
            gen_picker_shown: 60,
            gen_picker_selected: Vec::new(),
            gen_poll_at: 0.0,
            gen_last_prompt_key: String::new(),
            gen_lightbox: None,
            gen_trigger_drafts: HashMap::new(),
            gen_loaded: false,
            gen_loading: false,
            gen_meta_loaded: false,
            gen_meta_loading: false,
            gen_busy: false,
            artist_hover: None,
        }
    }
}

impl NoobaiState {
    pub fn service_url(&self) -> String {
        self.url
            .clone()
            .unwrap_or_else(|| NOOBAI_FALLBACK_URL.to_owned())
    }

    pub fn setting_str(&self, key: &str, default: &str) -> String {
        match self.settings.get(key) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Null) | None => default.to_owned(),
            Some(other) => other.to_string(),
        }
    }

    pub fn setting_f64(&self, key: &str, default: f64) -> f64 {
        match self.settings.get(key) {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(default),
            Some(Value::String(s)) => s.parse().unwrap_or(default),
            _ => default,
        }
    }

    pub fn setting_bool(&self, key: &str, default: bool) -> bool {
        match self.settings.get(key) {
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) != 0.0,
            Some(Value::String(s)) => s == "true" || s == "1",
            _ => default,
        }
    }

    pub fn set_setting(&mut self, key: &str, value: Value, now: f64) {
        self.settings.insert(key.to_owned(), value);
        self.settings_dirty = true;
        self.settings_flush_at = now + 0.32;
    }

    pub fn pref_str(&self, path: &str, default: &str) -> String {
        self.prefs
            .pointer(&format!("/{}", path.replace('.', "/")))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| default.to_owned())
    }

    pub fn pref_bool(&self, path: &str, default: bool) -> bool {
        self.prefs
            .pointer(&format!("/{}", path.replace('.', "/")))
            .and_then(Value::as_bool)
            .unwrap_or(default)
    }

    pub fn pref_set(&mut self, path: &str, value: Value, now: f64) {
        let parts: Vec<&str> = path.split('.').collect();
        let mut cur = &mut self.prefs;
        if !cur.is_object() {
            *cur = json!({});
        }
        for part in &parts[..parts.len() - 1] {
            let obj = cur.as_object_mut().expect("prefs object");
            let next = obj.entry((*part).to_owned()).or_insert_with(|| json!({}));
            if !next.is_object() {
                *next = json!({});
            }
            cur = next;
        }
        if let Some(obj) = cur.as_object_mut() {
            obj.insert(parts[parts.len() - 1].to_owned(), value);
        }
        self.prefs_dirty = true;
        self.prefs_flush_at = now + 0.8;
    }

    pub fn favorites(&self, kind: &str) -> HashSet<String> {
        let key = match kind {
            "char" => "char_favorites",
            "outfit" => "outfit_favorites",
            "scene" => "scene_favorites",
            "artist" => "artist_favorites",
            _ => return HashSet::new(),
        };
        self.server_state
            .get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn recents(&self, kind: &str) -> Vec<String> {
        let key = match kind {
            "char" => "recent_chars",
            "outfit" => "recent_outfits",
            "scene" => "recent_scenes",
            "artist" => "recent_artists",
            _ => return Vec::new(),
        };
        self.server_state
            .get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn active_outfit(&self) -> String {
        self.outfits
            .pointer("/_meta/active")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    }

    pub fn overrides(&self) -> Map<String, Value> {
        self.server_state
            .get("overrides")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    }

    pub fn lock_fields(&self) -> Vec<String> {
        split_csv(&self.setting_str("lock_fields", ""))
    }

    pub fn is_locked(&self, key: &str) -> bool {
        self.lock_fields().iter().any(|k| k == key)
    }

    pub fn selected_roles(&self) -> Vec<String> {
        self.setting_str("selected_roles", "")
            .split('|')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect()
    }

    pub fn selected_artists(&self) -> Vec<String> {
        split_csv(&self.setting_str("selected_artists", ""))
    }

    pub fn field_by_key(&self, key: &str) -> Option<(Value, Value)> {
        let sections = self.pools.get("sections")?.as_array()?;
        for sec in sections {
            if let Some(fields) = sec.get("fields").and_then(Value::as_array) {
                for field in fields {
                    if field.get("key").and_then(Value::as_str) == Some(key) {
                        return Some((field.clone(), sec.clone()));
                    }
                }
            }
        }
        None
    }

    pub fn section_weight(&self, id: &str) -> f64 {
        self.weights
            .pointer(&format!("/sections/{}", pointer_escape(id)))
            .and_then(Value::as_f64)
            .unwrap_or(1.0)
    }

    pub fn field_weight(&self, key: &str) -> f64 {
        self.weights
            .pointer(&format!("/fields/{}", pointer_escape(key)))
            .and_then(Value::as_f64)
            .unwrap_or(1.0)
    }

    pub fn option_weight(&self, key: &str, tags: &str) -> f64 {
        self.weights
            .pointer(&format!(
                "/options/{}",
                pointer_escape(&format!("{key}|{tags}"))
            ))
            .and_then(Value::as_f64)
            .unwrap_or(1.0)
    }

    pub fn set_section_weight(&mut self, id: &str, value: f64, now: f64) {
        set_weight_bucket(&mut self.weights, "sections", id, value);
        self.save_weights(now);
    }

    pub fn set_field_weight(&mut self, key: &str, value: f64, now: f64) {
        set_weight_bucket(&mut self.weights, "fields", key, value);
        self.save_weights(now);
    }

    pub fn set_option_weight(&mut self, key: &str, tags: &str, value: f64, now: f64) {
        set_weight_bucket(
            &mut self.weights,
            "options",
            &format!("{key}|{tags}"),
            value,
        );
        self.save_weights(now);
    }

    pub fn cycle_option_weight(&mut self, key: &str, tags: &str, now: f64) -> f64 {
        let cur = self.option_weight(key, tags);
        let next = if (cur - 1.0).abs() < 1e-9 {
            2.0
        } else if (cur - 2.0).abs() < 1e-9 {
            3.0
        } else if (cur - 3.0).abs() < 1e-9 {
            0.0
        } else {
            1.0
        };
        self.set_option_weight(key, tags, next, now);
        next
    }

    pub fn lock_field(&mut self, key: &str, tags: &str, field: &Value, now: f64) {
        if let Some(opts) = field.get("opts").and_then(Value::as_array) {
            for opt in opts {
                let opt_tags = option_tags(opt);
                if opt_tags != tags {
                    remove_weight_bucket(
                        &mut self.weights,
                        "options",
                        &format!("{key}|{opt_tags}"),
                    );
                }
            }
        }
        set_weight_bucket(&mut self.weights, "options", &format!("{key}|{tags}"), 3.0);
        let mut locks = self.lock_fields();
        if !locks.iter().any(|k| k == key) {
            locks.push(key.to_owned());
        }
        self.set_setting("lock_fields", Value::String(locks.join(",")), now);
        self.save_weights(now);
    }

    pub fn unlock_field(&mut self, key: &str, field: &Value, now: f64) {
        if let Some(opts) = field.get("opts").and_then(Value::as_array) {
            for opt in opts {
                let opt_tags = option_tags(opt);
                remove_weight_bucket(&mut self.weights, "options", &format!("{key}|{opt_tags}"));
            }
        }
        let locks: Vec<String> = self
            .lock_fields()
            .into_iter()
            .filter(|k| k != key)
            .collect();
        self.set_setting("lock_fields", Value::String(locks.join(",")), now);
        self.save_weights(now);
    }

    pub fn clear_locks(&mut self, keys: &[&str], now: f64) {
        let mut locks = self.lock_fields();
        locks.retain(|k| !keys.iter().any(|key| key == k));
        if let Some(options) = self
            .weights
            .get_mut("options")
            .and_then(Value::as_object_mut)
        {
            options
                .retain(|opt_key, _| !keys.iter().any(|k| opt_key.starts_with(&format!("{k}|"))));
        }
        self.set_setting("lock_fields", Value::String(locks.join(",")), now);
        self.save_weights(now);
    }

    pub fn reset_weights(&mut self, preset: &str, now: f64) {
        let mut sections = Map::new();
        match preset {
            "scene" => {
                sections.insert("scene".to_owned(), json!(2.5));
                sections.insert("lighting".to_owned(), json!(1.5));
                sections.insert("camera".to_owned(), json!(1.3));
                sections.insert("hair".to_owned(), json!(0.8));
                sections.insert("outfit".to_owned(), json!(0.7));
            }
            "outfit" => {
                sections.insert("outfit".to_owned(), json!(2.2));
                sections.insert("outfit_nsfw".to_owned(), json!(1.6));
                sections.insert("hair".to_owned(), json!(1.2));
                sections.insert("pose".to_owned(), json!(0.8));
            }
            "person" => {
                sections.insert("hair".to_owned(), json!(1.6));
                sections.insert("face".to_owned(), json!(1.6));
                sections.insert("body".to_owned(), json!(1.5));
                sections.insert("makeup".to_owned(), json!(1.2));
                sections.insert("outfit".to_owned(), json!(0.6));
                sections.insert("scene".to_owned(), json!(0.7));
            }
            _ => {}
        }
        self.weights = json!({"sections": sections, "fields": {}, "options": {}});
        self.save_weights(now);
    }

    pub fn save_weights(&mut self, now: f64) {
        let mut out = json!({"sections": {}, "fields": {}, "options": {}});
        for bucket in ["sections", "fields", "options"] {
            if let Some(map) = self.weights.get(bucket).and_then(Value::as_object) {
                for (k, v) in map {
                    let n = v.as_f64().unwrap_or(1.0);
                    if n.is_finite() && (n - 1.0).abs() > 1e-9 {
                        out[bucket][k] = json!(n);
                    }
                }
            }
        }
        let empty = ["sections", "fields", "options"].iter().all(|bucket| {
            out.get(*bucket)
                .and_then(Value::as_object)
                .is_some_and(Map::is_empty)
        });
        let raw = if empty {
            String::new()
        } else {
            out.to_string()
        };
        self.set_setting("weights_json", Value::String(raw), now);
    }

    pub fn load_weights(&mut self) {
        let raw = self.setting_str("weights_json", "");
        let mut weights = json!({"sections": {}, "fields": {}, "options": {}});
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) {
            for bucket in ["sections", "fields", "options"] {
                if let Some(obj) = map.get(bucket).and_then(Value::as_object) {
                    weights[bucket] = Value::Object(obj.clone());
                }
            }
        }
        self.weights = weights;
    }

    pub fn apply_prefs(&mut self) {
        self.tab = self.pref_str("tab", "chars");
        if !TABS.iter().any(|(id, _, _)| *id == self.tab) {
            self.tab = "chars".to_owned();
        }
        self.sub_scene = self.pref_str("sub.scene", "scenes");
        self.sub_detail = self.pref_str("sub.detail", "pose");
        self.pose_view = self.pref_str("detail.poseView", "tags");
        self.chars_query = self.pref_str("chars.query", "");
        self.chars_work = self.pref_str("chars.work", "");
        self.chars_gender = self.pref_str("chars.gender", "");
        self.chars_only_fav = self.pref_bool("chars.onlyFav", false);
        self.artists_scope = self.pref_str("artists.scope", "curated");
        self.artists_query = self.pref_str("artists.query", "");
        self.artists_style = self.pref_str("artists.style", "");
        self.artists_sort = self.pref_str("artists.sort", "hot");
        self.artists_only_fav = self.pref_bool("artists.onlyFav", false);
        self.outfits_query = self.pref_str("outfits.query", "");
        self.outfits_cat = self.pref_str("outfits.cat", "");
        self.outfits_only_fav = self.pref_bool("outfits.onlyFav", false);
        self.scenes_query = self.pref_str("scenes.query", "");
        self.scenes_group = self.pref_str("scenes.group", "");
        self.scenes_level = self.pref_str("scenes.level", "all");
        self.scenes_only_fav = self.pref_bool("scenes.onlyFav", false);
        self.detail_field_query = self.pref_str("detail.fieldQuery", "");
        self.detail_open = self
            .prefs
            .pointer("/detail/open")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        self.pose_picked = self
            .prefs
            .pointer("/posePicked")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        self.assemble_main = self.pref_str("assemble.main", "");
        self.assemble_supplement = self.pref_str("assemble.supplement", "");
        self.assemble_mode = self.pref_str("assemble.mode", "合并去重");
        self.assemble_level = self.pref_str("assemble.level", "不限");
        self.dict_query = self.pref_str("dict.query", "");
        self.dict_sec = self.pref_str("dict.sec", "");
        self.dict_level = self.pref_str("dict.level", "all");
        self.right_collapsed = self.pref_bool("rightCollapsed", false);
        self.manual_negative = self.pref_str("manualNegative", "");
        self.manual_negative_draft = self.manual_negative.clone();
        if let Some(last) = self.prefs.get("lastResult").cloned() {
            if last
                .get("text")
                .and_then(Value::as_str)
                .is_some_and(|t| !t.is_empty())
            {
                self.last = Some(last);
            }
        }
    }
}

fn pointer_escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn set_weight_bucket(weights: &mut Value, bucket: &str, key: &str, value: f64) {
    if !weights.is_object() {
        *weights = json!({"sections": {}, "fields": {}, "options": {}});
    }
    let obj = weights
        .as_object_mut()
        .expect("weights object")
        .entry(bucket.to_owned())
        .or_insert_with(|| json!({}));
    if !obj.is_object() {
        *obj = json!({});
    }
    if let Some(map) = obj.as_object_mut() {
        map.insert(key.to_owned(), json!(value));
    }
}

fn remove_weight_bucket(weights: &mut Value, bucket: &str, key: &str) {
    if let Some(map) = weights.get_mut(bucket).and_then(Value::as_object_mut) {
        map.remove(key);
    }
}

pub fn split_csv(value: &str) -> Vec<String> {
    value
        .split([',', '|'])
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn flatten_tags(value: &str) -> Vec<String> {
    value
        .split([',', '|'])
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn option_zh(opt: &Value) -> String {
    opt.get(0).and_then(Value::as_str).unwrap_or("").to_owned()
}

pub fn option_tags(opt: &Value) -> String {
    opt.get(1).and_then(Value::as_str).unwrap_or("").to_owned()
}

pub fn option_level(opt: &Value) -> i64 {
    opt.get(2).and_then(Value::as_i64).unwrap_or(0)
}

/// 解析 `/xyz/noobai/service` 的 `{success, url}`。
pub fn parse_service_url(value: &Value) -> Result<String, String> {
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("NoobAI 服务不可用")
            .to_owned());
    }
    value
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "服务响应缺少 url".to_owned())
}

// ── API ─────────────────────────────────────────────────────────────

pub fn spawn_get(ctx: &Context, state: &AppState, key: &'static str, path: String) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let base = state.noobai.service_url();
    let base = base.trim_end_matches('/').to_owned();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = api.get_json_url(&format!("{base}{path}"), 20);
        let _ = tx.send(AppEvent::Noobai {
            key: key.to_owned(),
            result,
        });
        ctx.request_repaint();
    });
}

pub fn spawn_post(ctx: &Context, state: &AppState, key: &'static str, path: &str, body: Value) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let base = state.noobai.service_url();
    let base = base.trim_end_matches('/').to_owned();
    let ctx = ctx.clone();
    let path = path.to_owned();
    std::thread::spawn(move || {
        let result = api.post_json_url(&format!("{base}{path}"), &body, 30);
        let _ = tx.send(AppEvent::Noobai {
            key: key.to_owned(),
            result,
        });
        ctx.request_repaint();
    });
}

pub fn spawn_load_all(ctx: &Context, state: &mut AppState) {
    if state.noobai.data_loading || state.noobai.data_loaded {
        return;
    }
    state.noobai.data_loading = true;
    state.noobai.data_error = None;
    let api = state.api.clone();
    let tx = state.tx.clone();
    let base = state.noobai.service_url();
    let base = base.trim_end_matches('/').to_owned();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = (|| -> Result<Value, String> {
            let pools = api.get_json_url(&format!("{base}/api/pools"), 20)?;
            let characters = api.get_json_url(&format!("{base}/api/characters"), 20)?;
            let artists = api.get_json_url(&format!("{base}/api/artists"), 20)?;
            let outfits = api.get_json_url(&format!("{base}/api/outfits"), 20)?;
            let scenes = api.get_json_url(&format!("{base}/api/scenes"), 20)?;
            let state_res = api.get_json_url(&format!("{base}/api/state"), 20)?;
            let settings_res = api.get_json_url(&format!("{base}/api/settings"), 20)?;
            Ok(json!({
                "pools": pools,
                "characters": characters,
                "artists": artists,
                "outfits": outfits,
                "scenes": scenes,
                "state": state_res.get("state").cloned().unwrap_or_else(|| json!({})),
                "settings": settings_res.get("settings").cloned().unwrap_or_else(|| json!({})),
            }))
        })();
        let _ = tx.send(AppEvent::Noobai {
            key: "load".to_owned(),
            result,
        });
        ctx.request_repaint();
    });
}

pub fn spawn_gen_data(ctx: &Context, state: &mut AppState, force: bool) {
    if state.noobai.gen_loading {
        return;
    }
    if state.noobai.gen_loaded && !force {
        return;
    }
    state.noobai.gen_loading = true;
    let api = state.api.clone();
    let tx = state.tx.clone();
    let base = state.noobai.service_url();
    let base = base.trim_end_matches('/').to_owned();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = (|| -> Result<Value, String> {
            let settings = api.get_json_url(&format!("{base}/api/gen/settings"), 20)?;
            let options = api
                .get_json_url(
                    &format!(
                        "{base}/api/gen/options{}",
                        if force { "?refresh=1" } else { "" }
                    ),
                    30,
                )
                .unwrap_or_else(|err| json!({"ok": false, "error": err}));
            let job = api
                .get_json_url(&format!("{base}/api/gen/job"), 20)
                .unwrap_or(Value::Null);
            Ok(json!({"settings": settings, "options": options, "job": job}))
        })();
        let _ = tx.send(AppEvent::Noobai {
            key: "gen_data".to_owned(),
            result,
        });
        ctx.request_repaint();
    });
}

pub fn spawn_gen_loras(ctx: &Context, state: &mut AppState, force: bool) {
    if state.noobai.gen_meta_loading {
        return;
    }
    if state.noobai.gen_meta_loaded && !force {
        return;
    }
    state.noobai.gen_meta_loading = true;
    let api = state.api.clone();
    let tx = state.tx.clone();
    let base = state.noobai.service_url();
    let base = base.trim_end_matches('/').to_owned();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = api.get_json_url(
            &format!(
                "{base}/api/gen/loras{}",
                if force { "?refresh=1" } else { "" }
            ),
            60,
        );
        let _ = tx.send(AppEvent::Noobai {
            key: "gen_loras".to_owned(),
            result,
        });
        ctx.request_repaint();
    });
}

pub fn spawn_gen_job(ctx: &Context, state: &AppState) {
    spawn_get(ctx, state, "gen_job", "/api/gen/job".to_owned());
}

pub fn spawn_gen_lora_words(ctx: &Context, state: &mut AppState, name: &str) {
    if name.is_empty()
        || state.noobai.gen_lora_words.contains_key(name)
        || state.noobai.gen_lora_words_pending.contains(name)
    {
        return;
    }
    state.noobai.gen_lora_words_pending.insert(name.to_owned());
    let api = state.api.clone();
    let tx = state.tx.clone();
    let base = state.noobai.service_url();
    let base = base.trim_end_matches('/').to_owned();
    let ctx = ctx.clone();
    let name_owned = name.to_owned();
    std::thread::spawn(move || {
        let result = api.get_json_url(
            &format!(
                "{base}/api/gen/lora-words?name={}",
                encode_uri_component(&name_owned)
            ),
            20,
        );
        let _ = tx.send(AppEvent::Noobai {
            key: format!("gen_lora_words:{name_owned}"),
            result,
        });
        ctx.request_repaint();
    });
}

pub fn spawn_patch_state(ctx: &Context, state: &AppState, patch: Value) {
    spawn_post(ctx, state, "patch_state", "/api/state", patch);
}

pub fn spawn_roll(ctx: &Context, state: &mut AppState, overrides: Option<Value>) {
    if state.noobai.busy {
        return;
    }
    state.noobai.busy = true;
    state.noobai.status = "抽取中…".to_owned();
    state.noobai.status_error = false;
    let body = build_roll_body(state, overrides);
    spawn_post(ctx, state, "roll", "/api/roll", body);
}

pub fn build_roll_body(state: &AppState, overrides: Option<Value>) -> Value {
    let nb = &state.noobai;
    let configured = nb.setting_f64("seed", -1.0) as i64;
    let seed = if configured >= 0 {
        configured
    } else {
        xyz_core::anima_library::random_seed() % SEED_MAX
    };
    let mut body = json!({
        "nsfw_level": nb.setting_str("nsfw_level", "sfw"),
        "seed": seed,
        "tag_cap": nb.setting_str("tag_cap", "自动"),
        "base_prob": nb.setting_f64("base_prob", 0.6),
        "quality_profile": nb.setting_str("quality_profile", "NoobAI 标准"),
        "disabled_sections": nb.setting_str("disabled_sections", ""),
        "lock_fields": nb.setting_str("lock_fields", ""),
        "force_role": nb.setting_str("force_role", ""),
        "weights_json": nb.weights.to_string(),
        "extra_body": nb.setting_str("extra_body", ""),
        "selected_roles": nb.setting_str("selected_roles", ""),
        "outfit_style": nb.setting_str("outfit_style", "随机"),
        "appearance_follow": nb.setting_bool("appearance_follow", true),
        "role_pick": nb.setting_bool("role_pick", false),
        "role_works": nb.setting_str("role_works", ""),
        "scene_pick": nb.setting_bool("scene_pick", false),
        "pick_pool_mode": nb.setting_str("pick_pool_mode", ""),
        "pick_pool_ids": nb.setting_str("pick_pool_ids", ""),
        "appearance_mode": nb.setting_str("appearance_mode", "完整核心"),
        "negative_profile": nb.setting_str("negative_profile", "自动（按档位）"),
        "negative_extra": nb.setting_str("negative_extra", ""),
        "rating_tag": nb.setting_bool("rating_tag", true),
        "outfit_prob": nb.setting_f64("outfit_prob", 60.0).clamp(0.0, 100.0),
        "avoid_repeat": nb.setting_bool("avoid_repeat", false),
        "active_outfit": nb.active_outfit(),
        "overrides": Value::Object(nb.overrides()),
    });
    if let Some(Value::Object(extra)) = overrides {
        if let Some(map) = body.as_object_mut() {
            for (k, v) in extra {
                map.insert(k, v);
            }
        }
    }
    body
}

pub fn handle_event(
    state: &mut AppState,
    ctx: &Context,
    key: &str,
    result: Result<Value, String>,
    now: f64,
) {
    match key {
        "load" => {
            state.noobai.data_loading = false;
            match result {
                Ok(value) => {
                    state.noobai.pools = value.get("pools").cloned().unwrap_or(Value::Null);
                    state.noobai.characters =
                        value.get("characters").cloned().unwrap_or(Value::Null);
                    state.noobai.artists = value.get("artists").cloned().unwrap_or(Value::Null);
                    state.noobai.outfits = value.get("outfits").cloned().unwrap_or(Value::Null);
                    state.noobai.scenes = value.get("scenes").cloned().unwrap_or(Value::Null);
                    state.noobai.server_state =
                        value.get("state").cloned().unwrap_or_else(|| json!({}));
                    state.noobai.settings = value
                        .get("settings")
                        .and_then(Value::as_object)
                        .cloned()
                        .unwrap_or_default();
                    state.noobai.data_loaded = true;
                    state.noobai.data_error = None;
                    state.noobai.load_weights();
                    let prefs = state
                        .noobai
                        .server_state
                        .get("ui")
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    state.noobai.prefs = if prefs.is_object() { prefs } else { json!({}) };
                    state.noobai.apply_prefs();
                    if let Some(last) = state.noobai.last.clone() {
                        let negative = last
                            .get("negative")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        state.noobai.last_auto_negative = negative;
                        if state.noobai.manual_negative.is_empty() {
                            state.noobai.manual_negative_draft =
                                state.noobai.last_auto_negative.clone();
                        }
                        if let Some(report) = last.get("report") {
                            if let Some(seed) = report.get("seed").and_then(Value::as_i64) {
                                state.noobai.status = format!("上次结果 · seed {seed}");
                            }
                        }
                    }
                    if state.noobai.chars_query.is_empty() {
                        state.noobai.chars_results = None;
                    }
                    if state.noobai.artists_query.is_empty() && state.noobai.artists_scope != "all"
                    {
                        state.noobai.artists_results = None;
                    }
                }
                Err(err) => {
                    state.noobai.data_error = Some(err);
                }
            }
        }
        "settings_saved" => {
            if let Err(err) = result {
                eprintln!("[noobai] 保存设置失败: {err}");
            }
        }
        "prefs_saved" => {
            if let Ok(value) = result {
                if let Some(server_state) = value.get("state") {
                    state.noobai.server_state = server_state.clone();
                }
                if let Some(outfits) = value.get("outfits") {
                    state.noobai.outfits = outfits.clone();
                }
            }
        }
        "patch_state" => match result {
            Ok(value) => {
                if let Some(server_state) = value.get("state") {
                    state.noobai.server_state = server_state.clone();
                }
                if let Some(outfits) = value.get("outfits") {
                    state.noobai.outfits = outfits.clone();
                }
            }
            Err(err) => {
                state.push_toast(ToastKind::Error, "状态保存失败", err, now);
            }
        },
        "roll" => {
            state.noobai.busy = false;
            match result {
                Ok(value) => {
                    let report_seed = value
                        .pointer("/report/seed")
                        .and_then(Value::as_i64)
                        .unwrap_or(-1);
                    state.noobai.last = Some(value.clone());
                    state.noobai.stale = false;
                    state.noobai.status =
                        format!("抽好了 · seed {report_seed}（点「固定 seed」可复现）");
                    state.noobai.status_error = false;
                    state.noobai.last_auto_negative = value
                        .get("negative")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    if state.noobai.manual_negative.is_empty() {
                        state.noobai.manual_negative_draft =
                            state.noobai.last_auto_negative.clone();
                    }
                    let slim = json!({
                        "text": value.get("text").cloned().unwrap_or(json!("")),
                        "negative": value.get("negative").cloned().unwrap_or(json!("")),
                        "cn_summary": value.get("cn_summary").cloned().unwrap_or(json!("")),
                        "report": value.get("report").cloned().unwrap_or(Value::Null),
                        "source": "roll",
                    });
                    state.noobai.pref_set("lastResult", slim, now);
                }
                Err(err) => {
                    state.noobai.status = format!("抽取失败：{err}");
                    state.noobai.status_error = true;
                    state.push_toast(ToastKind::Error, "抽取失败", err, now);
                }
            }
        }
        "assemble" => {
            state.noobai.assemble_busy = false;
            match result {
                Ok(value) => {
                    state.noobai.assemble_result = value
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    state.push_toast(ToastKind::Success, "已合并", "", now);
                }
                Err(err) => {
                    state.push_toast(ToastKind::Error, "合并失败", err, now);
                }
            }
        }
        "char_search" => {
            state.noobai.chars_loading = false;
            match result {
                Ok(value) => {
                    state.noobai.chars_results = Some(
                        value
                            .get("characters")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default(),
                    );
                    state.noobai.chars_index_total =
                        value.get("total").and_then(Value::as_u64).unwrap_or(0) as usize;
                }
                Err(_) => {
                    state.noobai.chars_results = Some(Vec::new());
                    state.noobai.chars_index_total = 0;
                }
            }
        }
        "artist_search" => {
            state.noobai.artists_loading = false;
            match result {
                Ok(value) => {
                    state.noobai.artists_results = Some(
                        value
                            .get("artists")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default(),
                    );
                    state.noobai.artists_index_total =
                        value.get("total").and_then(Value::as_u64).unwrap_or(0) as usize;
                }
                Err(_) => {
                    state.noobai.artists_results = Some(Vec::new());
                    state.noobai.artists_index_total = 0;
                }
            }
        }
        "artist_random" => match result {
            Ok(value) => {
                if let Some(tag) = value.pointer("/artist/tag").and_then(Value::as_str) {
                    let zh = value
                        .pointer("/artist/zh")
                        .and_then(Value::as_str)
                        .unwrap_or(tag);
                    state.noobai.set_setting(
                        "selected_artists",
                        Value::String(tag.to_owned()),
                        now,
                    );
                    state.push_toast(ToastKind::Info, "已随机选择画师", zh.to_owned(), now);
                }
            }
            Err(_) => {
                state.push_toast(ToastKind::Error, "随机抽取画师失败", "", now);
            }
        },
        "gen_data" => {
            state.noobai.gen_loading = false;
            match result {
                Ok(value) => {
                    if let Some(settings) = value.pointer("/settings/settings").cloned() {
                        state.noobai.gen_settings = Some(settings);
                    }
                    if let Some(options) = value.get("options").cloned() {
                        state.noobai.gen_options_error = options
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        state.noobai.gen_options = Some(options);
                    }
                    if let Some(job) = value.pointer("/job/job").cloned() {
                        state.noobai.gen_job = Some(job);
                    }
                    state.noobai.gen_loaded = true;
                    if std::env::var("XYZ_SHOTS_NOOBAI_MODAL").as_deref() == Ok("settings")
                        && !state.noobai.gen_settings_open
                    {
                        modals::open_gen_settings(state);
                    }
                }
                Err(err) => {
                    state.noobai.gen_options_error = err;
                }
            }
        }
        "gen_loras" => {
            state.noobai.gen_meta_loading = false;
            match result {
                Ok(value) => {
                    state.noobai.gen_loras_error = value
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    state.noobai.gen_loras = Some(
                        value
                            .get("items")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default(),
                    );
                    state.noobai.gen_meta_loaded = true;
                }
                Err(err) => {
                    state.noobai.gen_loras_error = err;
                }
            }
        }
        "gen_job" => {
            if let Ok(value) = result {
                if let Some(job) = value.get("job").cloned() {
                    let previous = state
                        .noobai
                        .gen_job
                        .as_ref()
                        .and_then(|j| j.get("status"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let status = job
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    state.noobai.gen_job = Some(job.clone());
                    sync_job_prompt(state, &job, now);
                    if status != "running" && previous == "running" {
                        match status.as_str() {
                            "done" => {
                                let count = job
                                    .get("images")
                                    .and_then(Value::as_array)
                                    .map(Vec::len)
                                    .unwrap_or(0);
                                state.push_toast(
                                    ToastKind::Success,
                                    "生成完成",
                                    format!("共 {count} 张"),
                                    now,
                                );
                            }
                            "stopped" => {
                                state.push_toast(ToastKind::Info, "已停止生成", "", now);
                            }
                            "error" => {
                                let err = job
                                    .get("error")
                                    .and_then(Value::as_str)
                                    .unwrap_or("未知错误");
                                state.push_toast(ToastKind::Error, "生成失败", err.to_owned(), now);
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        "gen_start" => {
            state.noobai.gen_busy = false;
            match result {
                Ok(value) => {
                    if let Some(job) = value.get("job").cloned() {
                        state.noobai.gen_job = Some(job.clone());
                        sync_job_prompt(state, &job, now);
                    }
                    let repeat = state
                        .noobai
                        .gen_job
                        .as_ref()
                        .and_then(|j| j.get("total"))
                        .and_then(Value::as_i64)
                        .unwrap_or(1);
                    let manual = !state.noobai.manual_negative.trim().is_empty();
                    let message = if repeat > 1 {
                        if manual {
                            format!("开始连抽 {repeat} 次 · 固定负向词")
                        } else {
                            format!("开始连抽 {repeat} 次")
                        }
                    } else if manual {
                        "开始生成 · 固定负向词".to_owned()
                    } else {
                        "开始生成".to_owned()
                    };
                    state.push_toast(ToastKind::Info, message, "", now);
                    state.noobai.gen_poll_at = 0.0;
                }
                Err(err) => {
                    state.push_toast(ToastKind::Error, "启动失败", err, now);
                }
            }
        }
        "gen_interrupt" => match result {
            Ok(value) => {
                if let Some(job) = value.get("job").cloned() {
                    state.noobai.gen_job = Some(job);
                }
                state.push_toast(ToastKind::Info, "已请求停止", "", now);
            }
            Err(err) => {
                state.push_toast(ToastKind::Error, "停止失败", err, now);
            }
        },
        "gen_save_settings" => match result {
            Ok(value) => {
                if let Some(settings) = value.get("settings").cloned() {
                    state.noobai.gen_settings = Some(settings);
                }
                state.noobai.gen_draft = None;
                state.noobai.gen_settings_open = false;
                state.push_toast(ToastKind::Success, "生图设置已保存", "", now);
            }
            Err(err) => {
                state.push_toast(ToastKind::Error, "保存失败", err, now);
            }
        },
        "gen_open_images" => match result {
            Ok(_) => {
                state.push_toast(ToastKind::Success, "已打开 NoobAI 图片目录", "", now);
            }
            Err(err) => {
                state.push_toast(ToastKind::Error, "打开失败", err, now);
            }
        },
        _ => {
            if let Some(name) = key.strip_prefix("gen_lora_words:") {
                state.noobai.gen_lora_words_pending.remove(name);
                let words = result
                    .ok()
                    .and_then(|value| {
                        value
                            .get("trigger_words")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect::<Vec<_>>()
                            })
                    })
                    .unwrap_or_default();
                state.noobai.gen_lora_words.insert(name.to_owned(), words);
            }
        }
    }
    let _ = ctx;
}

fn sync_job_prompt(state: &mut AppState, job: &Value, now: f64) {
    let Some(prompt) = job
        .get("prompt")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
    else {
        return;
    };
    let id = job.get("id").and_then(Value::as_str).unwrap_or("");
    let index = job.get("index").and_then(Value::as_i64).unwrap_or(0);
    let status = job.get("status").and_then(Value::as_str).unwrap_or("");
    let key = format!(
        "{id}:{index}:{}",
        if status == "running" { "run" } else { status }
    );
    if state.noobai.gen_last_prompt_key == key {
        return;
    }
    state.noobai.gen_last_prompt_key = key;
    let negative = job.get("negative").and_then(Value::as_str).unwrap_or("");
    if state.noobai.manual_negative.trim().is_empty() {
        state.noobai.last_auto_negative = negative.to_owned();
        state.noobai.manual_negative_draft = negative.to_owned();
    }
    let seed = job.get("seed").and_then(Value::as_i64).unwrap_or(-1);
    let total = job.get("total").and_then(Value::as_i64).unwrap_or(1);
    let index = job.get("index").and_then(Value::as_i64).unwrap_or(1);
    state.noobai.last = Some(json!({
        "text": prompt,
        "negative": negative,
        "cn_summary": if status == "running" { "连抽进行中：提示词会随每一张更新。" } else { "这是本次生图实际使用的提示词。" },
        "report": if seed >= 0 { json!({"seed": seed}) } else { Value::Null },
        "source": "gen",
        "gen_index": index,
        "gen_total": total,
        "gen_running": status == "running",
    }));
    state.noobai.stale = false;
    state.noobai.status = if status == "running" {
        format!("正在生成第 {index}/{total} 张 · 右栏显示的是它实际使用的提示词")
    } else {
        format!("本次生图已完成（第 {index}/{total} 张）")
    };
    state.noobai.status_error = false;
    let _ = now;
}

// ── 页面入口 ────────────────────────────────────────────────────────

pub fn show_header(_ui: &mut Ui, _cx: &mut UiCtx, _state: &mut AppState) {}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ui.input(|i| i.time);
    let rect = ui.available_rect_before_wrap();
    if rect.width() < 10.0 || rect.height() < 10.0 {
        return;
    }
    if state.noobai.url.is_none() && !state.noobai.loading && state.noobai.error.is_none() {
        state.open_noobai(&ctx);
    }
    if state.noobai.url.is_some() && !state.noobai.data_loaded && !state.noobai.data_loading {
        spawn_load_all(&ctx, state);
    }
    if state.noobai.data_loaded && !state.noobai.gen_loaded && !state.noobai.gen_loading {
        spawn_gen_data(&ctx, state, false);
    }
    tick_noobai(&ctx, state, now);

    if state.noobai.data_loaded {
        let top_h = 48.0;
        let tabs_h = 42.0;
        let top_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), top_h));
        let tabs_rect = Rect::from_min_size(
            egui::pos2(rect.left(), top_rect.bottom()),
            Vec2::new(rect.width(), tabs_h),
        );
        let body_rect = Rect::from_min_max(egui::pos2(rect.left(), tabs_rect.bottom()), rect.max);
        top_bar(ui, cx, state, top_rect, now);
        tabs_row(ui, cx, state, tabs_rect, now);
        let right_w = if state.noobai.right_collapsed {
            46.0
        } else {
            (body_rect.width() * 0.27).clamp(320.0, 412.0)
        };
        let left_rect = Rect::from_min_max(
            body_rect.min,
            egui::pos2(body_rect.right() - right_w, body_rect.bottom()),
        );
        let right_rect = Rect::from_min_max(
            egui::pos2(body_rect.right() - right_w, body_rect.top()),
            body_rect.max,
        );
        ui.painter().line_segment(
            [right_rect.left_top(), right_rect.left_bottom()],
            Stroke::new(1.0, theme.border()),
        );
        ui.painter()
            .rect_filled(right_rect, CornerRadius::ZERO, theme.surface_alt());
        let mut left_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(left_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        tabs::show_tab(&mut left_ui, cx, state, left_rect, now);
        let mut right_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(right_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        right_panel(&mut right_ui, cx, state, right_rect, now);
    } else {
        loading_view(ui, cx, state, rect, now);
    }
    modals::dict_drawer(&ctx, cx, state, now);
    modals::gen_settings_modal(&ctx, cx, state, now);
    modals::lora_picker_modal(&ctx, cx, state, now);
    modals::lightbox(&ctx, cx, state, now);
}

fn loading_view(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let painter = ui.painter().clone();
    let center = rect.center();
    if let Some(err) = state.noobai.data_error.clone() {
        painter.text(
            egui::pos2(center.x, center.y - 40.0),
            Align2::CENTER_CENTER,
            "NoobAI 词库加载失败",
            fonts::bold(15.0),
            theme.danger(),
        );
        painter.text(
            egui::pos2(center.x, center.y - 14.0),
            Align2::CENTER_CENTER,
            ellipsize(ui, &err, fonts::regular(12.0), rect.width() - 80.0),
            fonts::regular(12.0),
            theme.muted(),
        );
        let btn_rect =
            Rect::from_center_size(egui::pos2(center.x, center.y + 24.0), Vec2::new(96.0, 32.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(btn_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        if button_sized(
            &mut child,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Md,
            "重试",
            Some("RefreshCw"),
            true,
        )
        .clicked()
        {
            state.noobai.data_loading = false;
            state.noobai.data_error = None;
            spawn_load_all(&ctx, state);
        }
    } else if let Some(err) = state.noobai.error.clone() {
        painter.text(
            egui::pos2(center.x, center.y - 30.0),
            Align2::CENTER_CENTER,
            "NoobAI 服务未就绪",
            fonts::bold(15.0),
            theme.danger(),
        );
        painter.text(
            egui::pos2(center.x, center.y - 4.0),
            Align2::CENTER_CENTER,
            ellipsize(ui, &err, fonts::regular(12.0), rect.width() - 80.0),
            fonts::regular(12.0),
            theme.muted(),
        );
        let btn_rect =
            Rect::from_center_size(egui::pos2(center.x, center.y + 30.0), Vec2::new(96.0, 32.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(btn_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        if button_sized(
            &mut child,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Md,
            "重新检测",
            Some("RefreshCw"),
            true,
        )
        .clicked()
        {
            state.open_noobai(&ctx);
        }
    } else {
        ui.put(
            Rect::from_center_size(center, Vec2::new(220.0, 24.0)),
            egui::Label::new(
                egui::RichText::new("正在加载 NoobAI 词库…")
                    .font(fonts::regular(13.0))
                    .color(theme.muted()),
            ),
        );
    }
    let _ = now;
}

pub fn tick_noobai(ctx: &Context, state: &mut AppState, now: f64) {
    let nb = &mut state.noobai;
    if nb.settings_dirty && now >= nb.settings_flush_at {
        nb.settings_dirty = false;
        let body = Value::Object(nb.settings.clone());
        spawn_post(ctx, state, "settings_saved", "/api/settings", body);
    }
    if state.noobai.prefs_dirty && now >= state.noobai.prefs_flush_at {
        state.noobai.prefs_dirty = false;
        let prefs = state.noobai.prefs.clone();
        spawn_patch_state(ctx, state, json!({"ui": prefs}));
    }
    let running = state
        .noobai
        .gen_job
        .as_ref()
        .and_then(|j| j.get("status"))
        .and_then(Value::as_str)
        == Some("running");
    if running && now >= state.noobai.gen_poll_at {
        state.noobai.gen_poll_at = now + 0.8;
        spawn_gen_job(ctx, state);
    }
    if state.noobai.gen_lightbox.is_some() || state.noobai.gen_picker_open {
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
    }
}

// ── 顶栏 / 页签 ─────────────────────────────────────────────────────

fn top_bar(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let painter = ui.painter().clone();
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, theme.border()),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(14.0, 8.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let child = &mut child;
    child.spacing_mut().item_spacing.x = 10.0;
    let (icon_rect, _) = child.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
    cx.icon(child, "Tags", icon_rect, theme.accent());
    child.label(
        egui::RichText::new("NoobAI 抽取")
            .font(fonts::bold(16.0))
            .color(theme.text()),
    );
    let version = state
        .noobai
        .pools
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    if !version.is_empty() {
        child.label(
            egui::RichText::new(format!("v{version}"))
                .font(fonts::regular(11.0))
                .color(theme.muted()),
        );
    }
    child.add_space(4.0);
    let current_level = state.noobai.setting_str("nsfw_level", "sfw");
    for (index, lv) in LEVELS.iter().enumerate() {
        let active = current_level == *lv;
        let label = LEVEL_LABELS[index];
        let w = text_width(child, label, fonts::regular(12.0)) + 16.0;
        let (btn_rect, resp) = child.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
        let fill = if active {
            theme.accent()
        } else if resp.hovered() {
            theme.surface_hover()
        } else {
            Color32::TRANSPARENT
        };
        rounded_rect(&painter, btn_rect, 6, fill, None);
        painter.text(
            btn_rect.center(),
            Align2::CENTER_CENTER,
            label,
            fonts::regular(12.0),
            if active { theme.white() } else { theme.muted() },
        );
        if resp.clicked() {
            state
                .noobai
                .set_setting("nsfw_level", Value::String((*lv).to_owned()), now);
            state.noobai.stale = true;
        }
    }
    child.add_space(2.0);
    child.label(
        egui::RichText::new("seed")
            .font(fonts::regular(11.0))
            .color(theme.muted()),
    );
    let mut seed = state.noobai.setting_f64("seed", -1.0) as i64;
    let seed_rect = Rect::from_min_size(child.cursor().min, Vec2::new(96.0, 28.0));
    let mut seed_child = child.new_child(
        egui::UiBuilder::new()
            .max_rect(seed_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let seed_resp = seed_child.add(
        egui::DragValue::new(&mut seed)
            .range(-1..=SEED_MAX)
            .speed(1.0)
            .update_while_editing(false),
    );
    if seed_resp.changed() {
        state.noobai.set_setting("seed", json!(seed), now);
    }
    child.allocate_rect(seed_rect, Sense::hover());
    let (dice_rect, dice_resp) = child.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    rounded_rect(
        &painter,
        dice_rect,
        6,
        if dice_resp.hovered() {
            theme.surface_hover()
        } else {
            Color32::TRANSPARENT
        },
        Some(Stroke::new(1.0, theme.border())),
    );
    cx.icon(child, "Dices", dice_rect.shrink(6.0), theme.muted());
    if dice_resp.clicked() {
        let v = (xyz_core::anima_library::random_seed() % SEED_MAX).abs();
        state.noobai.set_setting("seed", json!(v), now);
    }
    child.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "词库字典",
            Some("Bookmark"),
            true,
        )
        .clicked()
        {
            state.noobai.dict_open = true;
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Primary,
            ButtonSize::Sm,
            "抽一次",
            Some("Sparkles"),
            !state.noobai.busy,
        )
        .clicked()
        {
            spawn_roll(ui.ctx(), state, None);
        }
    });
}

fn tabs_row(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let painter = ui.painter().clone();
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, theme.border()),
    );
    let mut x = rect.left() + 8.0;
    for (id, label, icon) in TABS {
        let active = state.noobai.tab == id;
        let font = fonts::regular(13.0);
        let w = text_width(ui, label, font.clone()) + 16.0 + 14.0 + 6.0;
        let tab_rect = Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(w, rect.height()));
        let resp = ui.interact(tab_rect, Id::unique(("noobai-tab", id)), Sense::click());
        let fg = if active || resp.hovered() {
            theme.text()
        } else {
            theme.muted()
        };
        let icon_rect = Rect::from_center_size(
            egui::pos2(tab_rect.left() + 16.0, tab_rect.center().y),
            Vec2::splat(14.0),
        );
        cx.icon(
            ui,
            icon,
            icon_rect,
            if active { theme.accent() } else { fg },
        );
        painter.text(
            egui::pos2(tab_rect.left() + 16.0 + 14.0 + 6.0, tab_rect.center().y),
            Align2::LEFT_CENTER,
            label,
            if active { fonts::bold(13.0) } else { font },
            fg,
        );
        if active {
            painter.line_segment(
                [
                    egui::pos2(tab_rect.left() + 4.0, tab_rect.bottom() - 1.0),
                    egui::pos2(tab_rect.right() - 4.0, tab_rect.bottom() - 1.0),
                ],
                Stroke::new(2.0, theme.accent()),
            );
        }
        if resp.clicked() {
            state.noobai.tab = (*id).to_owned();
            state
                .noobai
                .pref_set("tab", Value::String((*id).to_owned()), now);
        }
        x += w + 2.0;
    }
}

// ── 右栏结果台 + 生成台 ─────────────────────────────────────────────

fn right_panel(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    if state.noobai.right_collapsed {
        let rail = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 80.0));
        let resp = ui.interact(rail, Id::unique("noobai-rail"), Sense::click());
        let painter = ui.painter().clone();
        cx.icon(
            ui,
            "Columns3",
            Rect::from_center_size(
                egui::pos2(rail.center().x, rail.top() + 22.0),
                Vec2::splat(16.0),
            ),
            if resp.hovered() {
                theme.accent()
            } else {
                theme.muted()
            },
        );
        painter.text(
            egui::pos2(rail.center().x, rail.top() + 50.0),
            Align2::CENTER_CENTER,
            "结果",
            fonts::regular(11.5),
            theme.muted(),
        );
        if resp.clicked() {
            state.noobai.right_collapsed = false;
            state
                .noobai
                .pref_set("rightCollapsed", Value::Bool(false), now);
        }
        return;
    }
    // 生成台高度：头部 28 + 按钮 34+30 + 进度（运行中 34）+ 状态 18 + 结果网格
    let running = state
        .noobai
        .gen_job
        .as_ref()
        .and_then(|j| j.get("status"))
        .and_then(Value::as_str)
        == Some("running");
    let images = state
        .noobai
        .gen_job
        .as_ref()
        .and_then(|j| j.get("images"))
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let results_h = if images == 0 && !running {
        44.0
    } else {
        let cols = ((rect.width() - 24.0 + 8.0) / (100.0 + 8.0))
            .floor()
            .max(1.0) as usize;
        let rows = (images + if running { 1 } else { 0 })
            .div_ceil(cols)
            .clamp(1, 2);
        let cell_w = ((rect.width() - 24.0 - 8.0 * (cols - 1) as f32) / cols as f32).max(60.0);
        let cell_h = cell_w * 1.5;
        rows as f32 * cell_h + (rows.saturating_sub(1)) as f32 * 8.0
    };
    let dock_h = (28.0
        + 8.0
        + 34.0
        + 6.0
        + 30.0
        + 8.0
        + if running { 34.0 } else { 0.0 }
        + 8.0
        + 18.0
        + 8.0
        + results_h
        + 22.0)
        .min(rect.height() * 0.54);
    let dock_rect = Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - dock_h), rect.max);
    let body_rect = Rect::from_min_max(rect.min, egui::pos2(rect.right(), dock_rect.top()));
    ui.painter().line_segment(
        [dock_rect.left_top(), dock_rect.right_top()],
        Stroke::new(1.0, theme.border()),
    );
    result_body(ui, cx, state, body_rect, now);
    gen_dock(ui, cx, state, dock_rect, now);
    let _ = ctx;
}

fn result_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(12.0, 10.0)))
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    child.spacing_mut().item_spacing.y = 8.0;
    // 头部
    child.horizontal(|ui| {
        let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
        ui.painter()
            .circle_filled(dot_rect.center(), 3.0, theme.accent());
        ui.label(
            egui::RichText::new("结果")
                .font(fonts::bold(12.0))
                .color(theme.muted()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button_sized(
                ui,
                cx,
                ButtonKind::Ghost,
                ButtonSize::Sm,
                "",
                Some("Columns3"),
                true,
            )
            .on_hover_text("收起结果台")
            .clicked()
            {
                state.noobai.right_collapsed = true;
                state
                    .noobai
                    .pref_set("rightCollapsed", Value::Bool(true), now);
            }
            let has_text = state
                .noobai
                .last
                .as_ref()
                .and_then(|l| l.get("text"))
                .and_then(Value::as_str)
                .is_some_and(|t| !t.is_empty());
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "复制",
                Some("Copy"),
                has_text,
            )
            .clicked()
            {
                if let Some(text) = state
                    .noobai
                    .last
                    .as_ref()
                    .and_then(|l| l.get("text"))
                    .and_then(Value::as_str)
                {
                    ctx.copy_text(text.to_owned());
                    state.push_toast(ToastKind::Success, "已复制 Prompt", "", now);
                }
            }
            let has_seed = state
                .noobai
                .last
                .as_ref()
                .and_then(|l| l.pointer("/report/seed"))
                .and_then(Value::as_i64)
                .is_some();
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "固定 seed",
                None,
                has_seed,
            )
            .clicked()
            {
                if let Some(seed) = state
                    .noobai
                    .last
                    .as_ref()
                    .and_then(|l| l.pointer("/report/seed"))
                    .and_then(Value::as_i64)
                {
                    state.noobai.set_setting("seed", json!(seed), now);
                    state.noobai.settings_dirty = false;
                    let body = Value::Object(state.noobai.settings.clone());
                    spawn_post(&ctx, state, "settings_saved", "/api/settings", body);
                    state.noobai.status = format!("已固定 seed {seed} · 下次「抽一次」可复现");
                    state.push_toast(ToastKind::Success, "已固定这条 seed", "", now);
                }
            }
        });
    });
    if state.noobai.stale {
        egui::Frame::new()
            .fill(theme.accent_soft())
            .stroke(Stroke::new(1.0, theme.accent()))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(child, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("设置已变，当前结果可能过期")
                            .font(fonts::regular(12.0))
                            .color(theme.text()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Primary,
                            ButtonSize::Sm,
                            "重新抽取",
                            None,
                            !state.noobai.busy,
                        )
                        .clicked()
                        {
                            spawn_roll(ui.ctx(), state, None);
                        }
                    });
                });
            });
    }
    child.label(
        egui::RichText::new(&state.noobai.status)
            .font(fonts::regular(12.0))
            .color(if state.noobai.status_error {
                theme.danger()
            } else {
                theme.muted()
            }),
    );
    egui::ScrollArea::vertical()
        .id_salt("noobai-result-scroll")
        .auto_shrink([false, false])
        .show(child, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let last = state.noobai.last.clone();
            let text = last
                .as_ref()
                .and_then(|l| l.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let source = last
                .as_ref()
                .and_then(|l| l.get("source"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let gen_index = last
                .as_ref()
                .and_then(|l| l.get("gen_index"))
                .and_then(Value::as_i64);
            let gen_total = last
                .as_ref()
                .and_then(|l| l.get("gen_total"))
                .and_then(Value::as_i64);
            let gen_running = last
                .as_ref()
                .and_then(|l| l.get("gen_running"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Prompt")
                        .font(fonts::bold(11.5))
                        .color(theme.muted()),
                );
                if source == "gen" {
                    let tag = match (gen_index, gen_total) {
                        (Some(i), Some(t)) if gen_running => format!("生成中 {i}/{t}"),
                        (Some(i), Some(t)) => format!("第 {i}/{t} 张"),
                        _ => "生图".to_owned(),
                    };
                    ui.label(
                        egui::RichText::new(tag)
                            .font(fonts::regular(10.5))
                            .color(theme.muted()),
                    );
                }
            });
            let prompt_text = if text.is_empty() {
                "（还没有结果）".to_owned()
            } else {
                text.clone()
            };
            egui::Frame::new()
                .fill(theme.surface())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(8)
                .inner_margin(egui::Margin::symmetric(10, 9))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new(prompt_text)
                            .font(fonts::mono(12.0))
                            .color(if text.is_empty() {
                                theme.muted()
                            } else {
                                theme.text()
                            }),
                    );
                });
            if let Some(report) = last
                .as_ref()
                .and_then(|l| l.get("report"))
                .filter(|r| r.is_object())
            {
                let target_level = report
                    .get("target_level")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let real_level = report
                    .get("real_level")
                    .and_then(Value::as_i64)
                    .unwrap_or(-1);
                let n = report.get("n").and_then(Value::as_i64);
                let tokens = report
                    .get("tokens_est")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let chunks = report.get("chunks_n").and_then(Value::as_i64).unwrap_or(1);
                let core_used = report
                    .get("core_used")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let seed = report.get("seed").and_then(Value::as_i64).unwrap_or(-1);
                let mut pills: Vec<(String, String, bool, bool)> = Vec::new();
                pills.push((
                    "档位".to_owned(),
                    if target_level.is_empty() {
                        "—".to_owned()
                    } else {
                        level_label(target_level).to_owned()
                    },
                    false,
                    false,
                ));
                pills.push((
                    "落档".to_owned(),
                    if real_level >= 0 {
                        level_label_by_index(real_level).to_owned()
                    } else {
                        "—".to_owned()
                    },
                    false,
                    false,
                ));
                pills.push((
                    "标签".to_owned(),
                    n.map(|v| v.to_string()).unwrap_or_else(|| "—".to_owned()),
                    false,
                    false,
                ));
                pills.push(("token≈".to_owned(), tokens.to_string(), tokens > 75, false));
                pills.push(("分块".to_owned(), chunks.to_string(), false, false));
                if core_used {
                    pills.push(("核心".to_owned(), "已注入".to_owned(), false, true));
                }
                pills.push(("seed".to_owned(), seed.to_string(), false, false));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    for (k, v, warn, ok) in &pills {
                        pill(ui, &theme, k, v, *warn, *ok);
                    }
                });
                let checks = report
                    .get("checks")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let passed = checks
                    .iter()
                    .filter(|c| c.get("ok").and_then(Value::as_bool).unwrap_or(false))
                    .count();
                let open = state.noobai.checks_open || passed != checks.len();
                if fold_header(
                    ui,
                    cx,
                    &theme,
                    "自检",
                    &format!("{passed}/{} 通过", checks.len()),
                    open,
                ) {
                    state.noobai.checks_open = !open;
                }
                if open {
                    for check in &checks {
                        let ok = check.get("ok").and_then(Value::as_bool).unwrap_or(false);
                        ui.horizontal(|ui| {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            cx.icon(
                                ui,
                                if ok { "CheckCircle2" } else { "AlertTriangle" },
                                icon_rect,
                                if ok { theme.success() } else { theme.warning() },
                            );
                            ui.label(
                                egui::RichText::new(
                                    check.get("msg").and_then(Value::as_str).unwrap_or(""),
                                )
                                .font(fonts::regular(11.5))
                                .color(if ok {
                                    theme.text()
                                } else {
                                    theme.warning()
                                }),
                            );
                        });
                    }
                }
            }
            // 负向提示词
            let manual = !state.noobai.manual_negative.trim().is_empty();
            let neg_value = state.noobai.manual_negative_draft.trim().to_owned();
            let neg_meta = if neg_value.is_empty() {
                "无".to_owned()
            } else {
                format!(
                    "{} · {} 字符",
                    if manual { "手动" } else { "自动" },
                    neg_value.chars().count()
                )
            };
            let neg_open = state.noobai.neg_open;
            if fold_header(ui, cx, &theme, "负向提示词", &neg_meta, neg_open) {
                state.noobai.neg_open = !neg_open;
            }
            if neg_open {
                let mut draft = state.noobai.manual_negative_draft.clone();
                let resp = text_area(
                    ui,
                    &theme,
                    &mut draft,
                    "留空 = 每次生成用抽取的负向词；输入后固定用于生图",
                    3,
                    ui.available_width(),
                );
                if resp.changed() {
                    state.noobai.manual_negative_draft = draft.clone();
                    let value = draft.trim();
                    let next = if value.is_empty() || value == state.noobai.last_auto_negative {
                        String::new()
                    } else {
                        value.to_owned()
                    };
                    if next != state.noobai.manual_negative {
                        state.noobai.manual_negative = next.clone();
                        state
                            .noobai
                            .pref_set("manualNegative", Value::String(next), now);
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(if manual {
                            "手动负向词整条替换自动负向词，固定用于一键生图 / 连抽"
                        } else {
                            ""
                        })
                        .font(fonts::regular(11.0))
                        .color(theme.muted()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if manual
                            && button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "恢复自动",
                                None,
                                true,
                            )
                            .clicked()
                        {
                            state.noobai.manual_negative.clear();
                            state.noobai.pref_set(
                                "manualNegative",
                                Value::String(String::new()),
                                now,
                            );
                            state.noobai.manual_negative_draft =
                                state.noobai.last_auto_negative.clone();
                            state.push_toast(ToastKind::Info, "已恢复自动负向词", "", now);
                        }
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Ghost,
                            ButtonSize::Sm,
                            "",
                            Some("Copy"),
                            !neg_value.is_empty(),
                        )
                        .on_hover_text("复制负向词")
                        .clicked()
                        {
                            ctx.copy_text(neg_value.clone());
                            state.push_toast(ToastKind::Success, "已复制负向词", "", now);
                        }
                    });
                });
            }
            let cn = last
                .as_ref()
                .and_then(|l| l.get("cn_summary"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let cn_open = state.noobai.cn_open;
            if fold_header(ui, cx, &theme, "中文摘要", "", cn_open) {
                state.noobai.cn_open = !cn_open;
            }
            if cn_open {
                ui.label(
                    egui::RichText::new(if cn.is_empty() {
                        "抽取后会显示中文说明。"
                    } else {
                        cn.as_str()
                    })
                    .font(fonts::regular(12.0))
                    .color(if cn.is_empty() {
                        theme.muted()
                    } else {
                        theme.text()
                    }),
                );
            }
        });
}

fn pill(ui: &mut Ui, theme: &Theme, key: &str, value: &str, warn: bool, ok: bool) {
    let font = fonts::regular(11.0);
    let w = text_width(ui, key, font.clone()) + text_width(ui, value, font.clone()) + 18.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
    let painter = ui.painter().clone();
    let fill = if ok {
        theme.success_soft()
    } else if warn {
        theme.warning_soft()
    } else {
        theme.surface()
    };
    let stroke = if ok {
        theme.success()
    } else if warn {
        theme.warning()
    } else {
        theme.border()
    };
    rounded_rect(&painter, rect, 11, fill, Some(Stroke::new(1.0, stroke)));
    painter.text(
        egui::pos2(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        key,
        font.clone(),
        theme.muted(),
    );
    painter.text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        value,
        fonts::bold(11.0),
        if ok {
            theme.success()
        } else if warn {
            theme.warning()
        } else {
            theme.text()
        },
    );
}

fn fold_header(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    title: &str,
    meta: &str,
    open: bool,
) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    let painter = ui.painter().clone();
    let chevron = Rect::from_center_size(
        egui::pos2(rect.left() + 8.0, rect.center().y),
        Vec2::splat(12.0),
    );
    let color = if resp.hovered() {
        theme.text()
    } else {
        theme.muted()
    };
    cx.icon(
        ui,
        if open { "ChevronDown" } else { "ChevronRight" },
        chevron,
        color,
    );
    painter.text(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        fonts::bold(12.0),
        theme.text(),
    );
    if !meta.is_empty() {
        painter.text(
            egui::pos2(rect.right() - 4.0, rect.center().y),
            Align2::RIGHT_CENTER,
            meta,
            fonts::regular(11.0),
            theme.muted(),
        );
    }
    resp.clicked()
}

fn gen_dock(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(12.0, 10.0)))
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    child.spacing_mut().item_spacing.y = 8.0;
    let job = state.noobai.gen_job.clone().unwrap_or_else(|| json!({}));
    let running = job.get("status").and_then(Value::as_str) == Some("running");
    let images = job
        .get("images")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let settings = state
        .noobai
        .gen_settings
        .clone()
        .unwrap_or_else(|| json!({}));
    let repeat = settings
        .get("repeat")
        .and_then(Value::as_i64)
        .unwrap_or(1)
        .max(1);
    child.horizontal(|ui| {
        let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
        ui.painter()
            .circle_filled(dot_rect.center(), 3.0, theme.accent());
        ui.label(
            egui::RichText::new("生成")
                .font(fonts::bold(12.0))
                .color(theme.muted()),
        );
        ui.label(
            egui::RichText::new(format!("{} 张", images.len()))
                .font(fonts::regular(11.0))
                .color(theme.muted()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button_sized(
                ui,
                cx,
                ButtonKind::Ghost,
                ButtonSize::Sm,
                "",
                Some("ImageIcon"),
                true,
            )
            .on_hover_text("打开图片目录")
            .clicked()
            {
                spawn_post(
                    &ctx,
                    state,
                    "gen_open_images",
                    "/api/gen/open-images",
                    json!({}),
                );
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Ghost,
                ButtonSize::Sm,
                "",
                Some("Settings"),
                true,
            )
            .on_hover_text("生图设置（模型 / 尺寸 / LoRA）")
            .clicked()
            {
                modals::open_gen_settings(state);
            }
        });
    });
    let full_w = child.available_width();
    if button_sized(
        child,
        cx,
        ButtonKind::Primary,
        ButtonSize::Md,
        "一键生图",
        Some("Sparkles"),
        !running && !state.noobai.gen_busy,
    )
    .clicked()
    {
        modals::start_generation(&ctx, state, 1);
    }
    child.horizontal(|ui| {
        let stop_w = 76.0;
        let repeat_w = (ui.available_width() - stop_w - 6.0).max(80.0);
        if button_sized_w_local(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            &format!("连抽 {repeat} 次"),
            Some("Layers"),
            !running && !state.noobai.gen_busy,
            repeat_w,
        )
        .clicked()
        {
            modals::start_generation(&ctx, state, repeat);
        }
        if button_sized_w_local(
            ui,
            cx,
            ButtonKind::Danger,
            ButtonSize::Sm,
            "停止",
            Some("Square"),
            running,
            stop_w,
        )
        .clicked()
        {
            spawn_post(
                &ctx,
                state,
                "gen_interrupt",
                "/api/gen/interrupt",
                json!({}),
            );
        }
    });
    if running {
        let total = job.get("total").and_then(Value::as_i64).unwrap_or(repeat);
        let index = job
            .get("index")
            .and_then(Value::as_i64)
            .unwrap_or_else(|| job.get("done").and_then(Value::as_i64).unwrap_or(0) + 1);
        let value = job
            .get("progress_value")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let max = job
            .get("progress_total")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let percent = if max > 0.0 {
            ((value * 100.0) / max).round().clamp(0.0, 100.0) as i32
        } else {
            0
        };
        let (track, _) = child.allocate_exact_size(Vec2::new(full_w, 5.0), Sense::hover());
        let painter = child.painter().clone();
        rounded_rect(&painter, track, 3, theme.border_strong(), None);
        if percent > 0 {
            let fill = Rect::from_min_size(
                track.min,
                Vec2::new(track.width() * percent as f32 / 100.0, track.height()),
            );
            rounded_rect(&painter, fill, 3, theme.accent(), None);
        }
        child.horizontal(|ui| {
            let label = if max > 0.0 {
                format!("第 {index}/{total} 张 · {}/{} 步", value as i64, max as i64)
            } else {
                format!("第 {index}/{total} 张 · 等待采样")
            };
            ui.label(
                egui::RichText::new(label)
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if max > 0.0 {
                    ui.label(
                        egui::RichText::new(format!("{percent}%"))
                            .font(fonts::mono(11.0))
                            .color(theme.text()),
                    );
                }
            });
        });
    }
    let stat = if running {
        job.get("message")
            .and_then(Value::as_str)
            .unwrap_or("生成中")
            .to_owned()
    } else {
        let model = settings
            .get("checkpoint")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("自动选择模型")
            .to_owned();
        let model = model
            .strip_suffix(".safetensors")
            .unwrap_or(&model)
            .to_owned();
        let mut parts = vec![
            model,
            format!(
                "{}×{}",
                settings.get("width").and_then(Value::as_i64).unwrap_or(832),
                settings
                    .get("height")
                    .and_then(Value::as_i64)
                    .unwrap_or(1216)
            ),
            format!(
                "{}步 CFG {}",
                settings.get("steps").and_then(Value::as_i64).unwrap_or(28),
                settings.get("cfg").and_then(Value::as_f64).unwrap_or(5.5)
            ),
        ];
        if settings
            .get("hires_enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            parts.push("高清修复".to_owned());
        }
        let lora_count = settings
            .get("loras")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        if lora_count > 0 {
            parts.push(format!("LoRA {lora_count}"));
        }
        if !state.noobai.manual_negative.trim().is_empty() {
            parts.push("手动负向".to_owned());
        }
        parts.join(" · ")
    };
    child.label(
        egui::RichText::new(ellipsize(child, &stat, fonts::regular(11.0), full_w))
            .font(fonts::regular(11.0))
            .color(theme.muted()),
    );
    // 结果网格
    let grid_h = (child.available_height() - 2.0).max(40.0);
    egui::ScrollArea::vertical()
        .id_salt("noobai-gen-results")
        .max_height(grid_h)
        .auto_shrink([false, false])
        .show(child, |ui| {
            if images.is_empty() && !running {
                ui.label(
                    egui::RichText::new("还没有生成结果，点上方「一键生图」开始")
                        .font(fonts::regular(11.5))
                        .color(theme.muted()),
                );
                return;
            }
            let gap = 8.0;
            let avail = ui.available_width();
            let cols = (((avail + gap) / (100.0 + gap)).floor() as usize).max(1);
            let cell_w = ((avail - gap * (cols - 1) as f32) / cols as f32).max(60.0);
            let cell_h = cell_w * 1.5;
            let mut index = 0usize;
            let total = images.len();
            if running {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(cell_w, cell_h), Sense::hover());
                let painter = ui.painter().clone();
                rounded_rect(
                    &painter,
                    rect,
                    8,
                    theme.surface(),
                    Some(Stroke::new(1.0, theme.border())),
                );
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "生成中…",
                    fonts::regular(11.0),
                    theme.muted(),
                );
                index += 1;
            }
            while index < total + if running { 1 } else { 0 } {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for _ in 0..cols {
                        if index >= total + if running { 1 } else { 0 } {
                            break;
                        }
                        let image_index = if running {
                            if index == 0 {
                                index += 1;
                                continue;
                            }
                            total - (index - 1) - 1
                        } else {
                            total - 1 - index
                        };
                        index += 1;
                        let Some(image) = images.get(image_index) else {
                            continue;
                        };
                        let url = image
                            .get("url")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        let seed = image.get("seed").and_then(Value::as_i64).unwrap_or(0);
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(cell_w, cell_h), Sense::click());
                        let painter = ui.painter().clone();
                        rounded_rect(
                            &painter,
                            rect,
                            8,
                            theme.surface(),
                            Some(Stroke::new(
                                1.0,
                                if resp.hovered() {
                                    theme.accent()
                                } else {
                                    theme.border()
                                },
                            )),
                        );
                        if let Some((tex_id, size)) =
                            modals::gen_image_texture(ui.ctx(), state, &url)
                        {
                            let (u0, v0, u1, v1) = modals::cover_uv(size, rect.size());
                            rounded_image(
                                &painter,
                                tex_id,
                                rect,
                                CornerRadius::same(8),
                                Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
                                Color32::WHITE,
                            );
                        }
                        let label = format!("#{} · {seed}", image_index + 1);
                        let label_rect = Rect::from_min_max(
                            egui::pos2(rect.left(), rect.bottom() - 18.0),
                            rect.max,
                        );
                        painter.rect_filled(
                            label_rect,
                            CornerRadius {
                                nw: 0,
                                ne: 0,
                                sw: 8,
                                se: 8,
                            },
                            Color32::from_black_alpha(140),
                        );
                        painter.text(
                            label_rect.center(),
                            Align2::CENTER_CENTER,
                            label,
                            fonts::mono(10.0),
                            Color32::from_rgb(0xf5, 0xf5, 0xf4),
                        );
                        if resp.clicked() {
                            state.noobai.gen_lightbox = Some(image_index);
                        }
                    }
                });
            }
        });
    let _ = now;
}

#[allow(clippy::too_many_arguments)]
fn button_sized_w_local(
    ui: &mut Ui,
    cx: &mut UiCtx,
    kind: ButtonKind,
    size: ButtonSize,
    label: &str,
    icon: Option<&str>,
    enabled: bool,
    width: f32,
) -> egui::Response {
    let rect = Rect::from_min_size(ui.cursor().min, Vec2::new(width, 30.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let resp =
        xyz_ui::widgets::button_sized_w(&mut child, cx, kind, size, label, icon, enabled, width);
    ui.allocate_rect(rect, Sense::hover());
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_service_url_and_errors() {
        let url =
            parse_service_url(&json!({"success": true, "url": "http://127.0.0.1:9135/"})).unwrap();
        assert_eq!(url, "http://127.0.0.1:9135/");
        assert!(parse_service_url(&json!({"success": true})).is_err());
        assert_eq!(
            parse_service_url(&json!({"success": false, "error": "down"})).unwrap_err(),
            "down"
        );
    }

    #[test]
    fn default_service_url_falls_back() {
        let state = NoobaiState::default();
        assert_eq!(state.service_url(), NOOBAI_FALLBACK_URL);
    }
}
