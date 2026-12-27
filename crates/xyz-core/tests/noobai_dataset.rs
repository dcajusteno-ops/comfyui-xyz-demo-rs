//! 移植 `internal/noobai/engine_test.go` 的词库/搜索用例。

use std::sync::{Arc, OnceLock};

use serde_json::Value;
use xyz_core::noobai::dataset::Dataset;
use xyz_core::noobai::engine::Engine;
use xyz_core::noobai::pinyin::pinyin_initials;
use xyz_core::noobai::state::{Settings, State};

fn dataset() -> Arc<Dataset> {
    static DS: OnceLock<Arc<Dataset>> = OnceLock::new();
    DS.get_or_init(|| Arc::new(Dataset::load().expect("load dataset")))
        .clone()
}

fn new_engine() -> Engine {
    Engine::new(dataset(), State::default(), None)
}

#[test]
fn data_scale() {
    let ds = dataset();
    assert_eq!(ds.sections.len(), 15);
    let options: usize = ds
        .sections
        .iter()
        .flat_map(|section| section.fields.iter())
        .map(|field| field.opts.len())
        .sum();
    let fields: usize = ds.sections.iter().map(|section| section.fields.len()).sum();
    assert_eq!(options, 3018);
    assert_eq!(fields, 52);
    assert_eq!(ds.characters.len(), 754);
    assert_eq!(ds.works.len(), 154);
    assert_eq!(ds.artist_count(), 600);
    assert!(ds.artist_index_count() >= 42000);
    assert_eq!(ds.artist_styles.len(), 6);
    assert_eq!(ds.outfits.len(), 381);
    assert_eq!(ds.scenes.len(), 457);
    assert!(ds.index_count() >= 14000);
    let order = [
        "quality",
        "count",
        "artist",
        "hair",
        "face",
        "body",
        "makeup",
        "outfit",
        "outfit_nsfw",
        "pose",
        "pose_nsfw",
        "scene",
        "lighting",
        "camera",
        "style",
    ];
    for (index, id) in order.iter().enumerate() {
        assert_eq!(ds.sections[index].id, *id);
    }
}

#[test]
fn pinyin_initials_match() {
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
    let ds = dataset();
    for character in &ds.characters {
        if !character.zh.is_empty() {
            assert!(
                !character.pinyin_abbr.is_empty(),
                "角色 {} 缺少拼音首字母",
                character.zh
            );
        }
    }
}

#[test]
fn character_search_aliases() {
    let ds = dataset();
    let cases = [
        ("zl", "zhongli"),
        ("金闪闪", "gilgamesh"),
        ("红A", "emiya"),
        ("散兵", "wanderer"),
        ("5t5", "gojo"),
        ("兵长", "levi"),
        ("波奇酱", "gotou hitori"),
        ("海哥", "alhaitham"),
    ];
    for (query, want) in cases {
        let result = serde_json::to_value(ds.search_characters(query, "", 120, 0)).unwrap();
        let found = result["characters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|character| character["tag"].as_str().unwrap_or("").contains(want));
        assert!(found, "搜索 {query} 未命中 {want}");
    }
}

#[test]
fn tag_level_index() {
    let engine = new_engine();
    let cases = [
        ("nude", 2),
        ("bikini", 1),
        ("sex", 3),
        ("gangbang", 4),
        ("black hair", 0),
        ("masterpiece", 0),
    ];
    for (tag, want) in cases {
        assert!(engine.tag_level(tag) >= want, "tagLevel({tag}) < {want}");
    }
    assert_eq!(engine.tag_level("black hair"), 0);
}

#[test]
fn health_payload() {
    let ds = dataset();
    let health = serde_json::to_value(ds.health_response(&Settings::default())).unwrap();
    let counts = &health["counts"];
    assert_eq!(counts["sections"], 15);
    assert_eq!(counts["characters"], 754);
    assert_eq!(counts["outfits"], 381);
    assert_eq!(counts["scenes"], 457);
    assert_eq!(counts["artists"], 600);
    assert!(counts["artist_index"].as_u64().unwrap() >= 42000);
    assert_eq!(counts["options"], 3018);
}

#[test]
fn artists_data() {
    let ds = dataset();
    let payload = serde_json::to_value(ds.artists_payload()).unwrap();
    assert_eq!(payload["count"], 600);
    assert_eq!(payload["styles"].as_array().unwrap().len(), 6);
    for artist in &ds.artists {
        assert!(!artist.tag.is_empty());
        assert!(!artist.zh.is_empty());
        assert!(artist.post_count >= 50);
        assert!(!artist.pinyin_abbr.is_empty());
    }
}

#[test]
fn artist_index_and_search() {
    let ds = dataset();
    assert!(ds.artist_index_count() >= 42000);
    let res = serde_json::to_value(ds.search_artists("wlop", "", "", "", 5, 0)).unwrap();
    assert!(res["total"].as_u64().unwrap() > 0);
    let found = res["artists"].as_array().unwrap().iter().any(|artist| {
        artist["tag"]
            .as_str()
            .unwrap_or("")
            .to_lowercase()
            .contains("wlop")
    });
    assert!(found, "wlop not found: {res}");

    let res = serde_json::to_value(ds.search_artists("ciloranko", "", "", "", 5, 0)).unwrap();
    assert!(res["total"].as_u64().unwrap() > 0);
    let found = res["artists"].as_array().unwrap().iter().any(|artist| {
        artist["tag"]
            .as_str()
            .unwrap_or("")
            .to_lowercase()
            .contains("ciloranko")
    });
    assert!(found, "ciloranko not found: {res}");
}

#[test]
fn artist_roll() {
    let mut engine = new_engine();
    let res_pick = engine.roll(
        serde_json::json!({"nsfw_level": "sfw", "artist_pick": true, "artist_style": "唯美厚涂", "seed": 42})
            .as_object()
            .unwrap(),
    );
    assert!(res_pick["cn_summary"].as_str().unwrap().contains("画师:"));

    let res_force = engine.roll(
        serde_json::json!({"nsfw_level": "sfw", "selected_artists": "wlop, ciloranko", "seed": 42})
            .as_object()
            .unwrap(),
    );
    let text = res_force["text"].as_str().unwrap();
    assert!(text.contains("wlop"), "{text}");
    assert!(text.contains("ciloranko"), "{text}");
    let summary = res_force["cn_summary"].as_str().unwrap();
    assert!(summary.contains("画师: WLOP (王凌)"), "{summary}");
    assert!(summary.contains("画师: Ciloranko"), "{summary}");
    let pos_count = text.find("1girl");
    let pos_artist = text.find("wlop");
    let pos_hair = text.find("hair");
    if let (Some(count), Some(artist), Some(hair)) = (pos_count, pos_artist, pos_hair) {
        assert!(count < artist, "posCount ({count}) >= posArtist ({artist})");
        assert!(artist < hair, "posArtist ({artist}) >= posHair ({hair})");
    }
}

#[test]
fn search_payload_shapes() {
    let ds = dataset();
    let res = serde_json::to_value(ds.search_characters("kafka", "", 80, 0)).unwrap();
    assert_eq!(res["ok"], Value::Bool(true));
    assert!(res["characters"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["tag"] == "kafka (honkai: star rail)"));
    let res = serde_json::to_value(ds.search_artists("", "", "name", "curated", 10, 0)).unwrap();
    assert_eq!(res["curated_count"], 600);
    assert_eq!(res["count"], 10);
    let res = serde_json::to_value(ds.search_artists("wlop", "", "hot", "all", 5, 0)).unwrap();
    assert!(res["total"].as_u64().unwrap() >= 1);
}
