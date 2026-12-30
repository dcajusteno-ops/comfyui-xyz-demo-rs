//! 移植 `internal/noobai/{engine,generation,lora}_test.go` 的引擎/生图设置用例。

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use serde_json::{json, Map, Value};
use xyz_core::noobai::dataset::Dataset;
use xyz_core::noobai::engine::Engine;
use xyz_core::noobai::state::{
    load_state, normalize_generation_settings, parse_generation_patch, save_state,
    GenerationSettings, LoraRef, State,
};
use xyz_core::resolution::{ResolutionParams, RATIO_PHOTO_V, RATIO_STANDARD_V};

fn dataset() -> Arc<Dataset> {
    static DS: OnceLock<Arc<Dataset>> = OnceLock::new();
    DS.get_or_init(|| Arc::new(Dataset::load().expect("load dataset")))
        .clone()
}

fn new_engine() -> Engine {
    Engine::new(dataset(), State::default(), None)
}

fn roll(engine: &mut Engine, params: Value) -> Value {
    let mut base = json!({
        "nsfw_level": "sfw",
        "seed": 1,
        "tag_cap": "自动",
        "base_prob": 0.6,
        "quality_profile": "NoobAI 标准",
        "outfit_style": "随机",
        "outfit_prob": 60,
        "appearance_follow": true,
        "appearance_mode": "完整核心",
        "negative_profile": "自动（按档位）",
        "rating_tag": true,
    });
    if let (Some(base_map), Some(over_map)) = (base.as_object_mut(), params.as_object()) {
        for (key, value) in over_map {
            base_map.insert(key.clone(), value.clone());
        }
    }
    engine.roll(base.as_object().unwrap())
}

fn tags_of(result: &Value) -> Vec<String> {
    result["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

fn tag_set(result: &Value) -> HashSet<String> {
    tags_of(result).into_iter().collect()
}

fn report_of(result: &Value) -> &Value {
    &result["report"]
}

#[test]
fn level_gating() {
    let mut engine = new_engine();
    for (tier, level) in ["sfw", "suggestive"].iter().enumerate() {
        for seed in 1000..1012 {
            let result = roll(&mut engine, json!({"nsfw_level": level, "seed": seed}));
            for tag in tags_of(&result) {
                let got = engine.tag_level(&tag);
                assert!(
                    got <= tier as i32,
                    "{level} 档出现超档 tag {tag} (level {got})"
                );
            }
        }
    }
}

#[test]
fn sfw_blocks_nsfw() {
    let mut engine = new_engine();
    let banned = [
        "nude",
        "topless",
        "bottomless",
        "bikini",
        "lingerie",
        "panties",
        "bra",
        "sex",
        "fellatio",
        "bondage",
        "nipples",
        "cleavage",
    ];
    for seed in 5000..5020 {
        let set = tag_set(&roll(&mut engine, json!({"seed": seed})));
        for tag in banned {
            assert!(!set.contains(tag), "sfw 出现 {tag}");
        }
    }
}

#[test]
fn determinism() {
    let mut engine = new_engine();
    let a = roll(
        &mut engine,
        json!({"nsfw_level": "suggestive", "seed": 2026}),
    );
    let b = roll(
        &mut engine,
        json!({"nsfw_level": "suggestive", "seed": 2026}),
    );
    assert_eq!(a["text"], b["text"]);
    let c = roll(
        &mut engine,
        json!({"nsfw_level": "suggestive", "seed": 2027}),
    );
    assert_ne!(a["text"], c["text"]);
}

#[test]
fn tag_cap() {
    let mut engine = new_engine();
    let result = roll(&mut engine, json!({"seed": 77, "tag_cap": "24"}));
    assert!(report_of(&result)["n"].as_u64().unwrap() <= 25);
    assert!(tags_of(&result).len() <= 25);
}

#[test]
fn extra_body_level_filter() {
    let mut engine = new_engine();
    let result = roll(&mut engine, json!({"seed": 9, "extra_body": "nude, smile"}));
    let set = tag_set(&result);
    assert!(set.contains("smile"));
    assert!(!set.contains("nude"));
    assert!(!report_of(&result)["notes"].as_array().unwrap().is_empty());
}

#[test]
fn selected_role() {
    let mut engine = new_engine();
    let result = roll(
        &mut engine,
        json!({"seed": 11, "selected_roles": "shinomiya kaguya"}),
    );
    let set = tag_set(&result);
    for tag in [
        "shinomiya kaguya",
        "kaguya-sama wa kokurasetai",
        "black hair",
        "red eyes",
    ] {
        assert!(
            set.contains(tag),
            "指定角色缺少 {tag}: {:?}",
            tags_of(&result)
        );
    }
}

#[test]
fn two_roles_force_2girls() {
    let mut engine = new_engine();
    let result = roll(
        &mut engine,
        json!({"seed": 12, "selected_roles": "shinomiya kaguya|fujiwara chika"}),
    );
    let set = tag_set(&result);
    assert!(set.contains("2girls") && !set.contains("1girl") && !set.contains("solo"));
}

#[test]
fn short_role_name() {
    let mut engine = new_engine();
    for seed in 0..10 {
        let result = roll(
            &mut engine,
            json!({"seed": seed, "selected_roles": "kafka"}),
        );
        let set = tag_set(&result);
        assert!(set.contains("kafka (honkai: star rail)"));
        assert!(set.contains("1girl") && set.contains("solo"));
    }
}

#[test]
fn core_injection_and_modes() {
    let mut engine = new_engine();
    let full = roll(
        &mut engine,
        json!({"seed": 1, "selected_roles": "shinomiya kaguya"}),
    );
    let full_set = tag_set(&full);
    for tag in [
        "short hair",
        "parted bangs",
        "hair ribbon",
        "black hair",
        "red eyes",
    ] {
        assert!(full_set.contains(tag), "完整核心缺少 {tag}");
    }
    assert!(!full_set.contains("long hair"));
    assert_eq!(report_of(&full)["core_used"], Value::Bool(true));

    let color = roll(
        &mut engine,
        json!({"seed": 1, "selected_roles": "shinomiya kaguya", "appearance_mode": "仅发色瞳色"}),
    );
    assert!(!tag_set(&color).contains("folded ponytail"));
    let off = roll(
        &mut engine,
        json!({"seed": 1, "selected_roles": "shinomiya kaguya", "appearance_follow": false}),
    );
    assert!(!tag_set(&off).contains("folded ponytail"));
}

#[test]
fn negative_profiles() {
    let mut engine = new_engine();
    let cases = [
        ("NoobAI 官方", "", "worst quality"),
        ("WAI 官方", "", "bad quality"),
        ("不加负面", "", ""),
        ("自定义追加", "foo, bar", "foo, bar"),
    ];
    for (profile, extra, want) in cases {
        let result = roll(
            &mut engine,
            json!({"seed": 2, "negative_profile": profile, "negative_extra": extra}),
        );
        let negative = result["negative"].as_str().unwrap();
        if want.is_empty() {
            assert_eq!(negative, "", "{profile}");
        } else {
            assert!(
                negative.contains(want),
                "{profile} 负向词缺少 {want}: {negative}"
            );
        }
    }
}

#[test]
fn lazypos_always_first() {
    let mut engine = new_engine();
    for profile in ["", "不加画质串", "极简", "NoobAI 精细"] {
        let mut params = json!({"seed": 7});
        if !profile.is_empty() {
            params["quality_profile"] = json!(profile);
        }
        let tags = tags_of(&roll(&mut engine, params));
        assert_eq!(
            tags.first().map(String::as_str),
            Some("lazypos"),
            "{profile}"
        );
    }
}

#[test]
fn rating_tags() {
    let mut engine = new_engine();
    let sfw = roll(&mut engine, json!({"seed": 3}));
    assert!(tag_set(&sfw).contains("safe"));
    let off = roll(&mut engine, json!({"seed": 3, "rating_tag": false}));
    assert!(!tag_set(&off).contains("safe"));
    let any = roll(&mut engine, json!({"seed": 3, "nsfw_level": "any"}));
    assert!(!tag_set(&any).contains("safe"));
    let wai = roll(
        &mut engine,
        json!({"seed": 3, "nsfw_level": "suggestive", "quality_profile": "WAI Illustrious"}),
    );
    assert!(tag_set(&wai).contains("sensitive"));
}

#[test]
fn tokens_and_chunks() {
    let mut engine = new_engine();
    let result = roll(&mut engine, json!({"seed": 4}));
    let chunks = result["chunks"].as_array().unwrap();
    let mut flat: Vec<String> = Vec::new();
    for chunk in chunks {
        for tag in chunk.as_array().unwrap() {
            flat.push(tag.as_str().unwrap().to_owned());
        }
    }
    assert_eq!(flat, tags_of(&result));
    assert!(!chunks.is_empty());
    assert!(report_of(&result)["tokens_est"].as_u64().unwrap() > 0);
}

#[test]
fn outfit_probability() {
    let mut engine = new_engine();
    for seed in 0..6 {
        let result = roll(&mut engine, json!({"seed": seed, "outfit_prob": 0}));
        assert_eq!(report_of(&result)["outfit_id"], "");
    }
    for seed in 0..6 {
        let result = roll(&mut engine, json!({"seed": seed, "outfit_prob": 100}));
        assert_ne!(report_of(&result)["outfit_id"], "");
    }
}

#[test]
fn avoid_repeat() {
    let mut engine = new_engine();
    let first = roll(
        &mut engine,
        json!({"seed": 1, "avoid_repeat": true, "outfit_prob": 100, "scene_pick": true}),
    );
    let second = roll(
        &mut engine,
        json!({"seed": 2, "avoid_repeat": true, "outfit_prob": 100, "scene_pick": true}),
    );
    assert_ne!(
        report_of(&first)["outfit_id"],
        report_of(&second)["outfit_id"]
    );
    assert_ne!(
        report_of(&first)["scene_id"],
        report_of(&second)["scene_id"]
    );
    assert_eq!(report_of(&second)["avoid_hit"], Value::Bool(true));
}

#[test]
fn scene_pick() {
    let mut engine = new_engine();
    let result = roll(
        &mut engine,
        json!({"seed": 13, "pick_pool_ids": "sc_cafe_window", "pick_pool_mode": "scene"}),
    );
    let set = tag_set(&result);
    for tag in ["cafe", "window light", "sitting"] {
        assert!(set.contains(tag), "指定场景缺少 {tag}");
    }
    assert!(result["cn_summary"]
        .as_str()
        .unwrap()
        .contains("咖啡店窗边"));
}

#[test]
fn outfit_style() {
    let mut engine = new_engine();
    let ds = dataset();
    let mut school: HashSet<String> = HashSet::new();
    for outfit in &ds.outfits {
        if outfit.cat != "school" {
            continue;
        }
        for value in outfit.tags.values() {
            for tag in xyz_core::noobai::util::split_tags(value) {
                school.insert(tag);
            }
        }
    }
    let mut hit = false;
    for seed in 14..20 {
        let set = tag_set(&roll(
            &mut engine,
            json!({"seed": seed, "outfit_style": "校园"}),
        ));
        if school.iter().any(|tag| set.contains(tag)) {
            hit = true;
            break;
        }
    }
    assert!(hit, "校园风格未抽到校园套装标签");
}

#[test]
fn quality_profiles() {
    let mut engine = new_engine();
    let minimal = roll(&mut engine, json!({"seed": 15, "quality_profile": "极简"}));
    assert!(minimal["text"]
        .as_str()
        .unwrap()
        .starts_with("lazypos, best quality"));
    let none = roll(
        &mut engine,
        json!({"seed": 15, "quality_profile": "不加画质串"}),
    );
    let text = none["text"].as_str().unwrap();
    assert!(!text.contains("best quality"));
    assert!(text.starts_with("lazypos"));
}

#[test]
fn lock_option() {
    let mut engine = new_engine();
    let weights = json!({"options": {"hair.color|silver hair": 3}}).to_string();
    let result = roll(&mut engine, json!({"seed": 17, "weights_json": weights}));
    assert!(tag_set(&result).contains("silver hair"));
}

#[test]
fn disable_outfit_section() {
    let mut engine = new_engine();
    let ds = dataset();
    let mut outfit_tags: HashSet<String> = HashSet::new();
    for outfit in &ds.outfits {
        for (slot, value) in &outfit.tags {
            if slot == "accessory" {
                continue;
            }
            for tag in xyz_core::noobai::util::split_tags(value) {
                outfit_tags.insert(tag);
            }
        }
    }
    let weights = json!({"sections": {"outfit": 0}}).to_string();
    let result = roll(&mut engine, json!({"seed": 16, "weights_json": weights}));
    for tag in tags_of(&result) {
        assert!(!outfit_tags.contains(&tag), "关闭服装段后仍出现 {tag}");
    }
}

#[test]
fn core_yields_to_active_outfit() {
    let mut engine = new_engine();
    let mut patch = Map::new();
    patch.insert("active_outfit".to_owned(), json!("sailor_uniform"));
    engine.update_state(&patch).unwrap();
    let result = roll(
        &mut engine,
        json!({"seed": 5, "selected_roles": "shinomiya kaguya"}),
    );
    let set = tag_set(&result);
    assert!(set.contains("serafuku"), "{:?}", tags_of(&result));
    assert!(!set.contains("shuuchiin academy school uniform"));
    assert!(set.contains("black hair") && set.contains("red eyes"));
    let notes = report_of(&result)["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(notes.contains("已启用服装库覆盖"), "{notes}");
    let mut patch = Map::new();
    patch.insert("active_outfit".to_owned(), json!(""));
    engine.update_state(&patch).unwrap();
}

#[test]
fn core_yields_to_locked_field() {
    let mut engine = new_engine();
    let result = roll(
        &mut engine,
        json!({"seed": 5, "selected_roles": "shinomiya kaguya", "lock_fields": "hair.length"}),
    );
    let set = tag_set(&result);
    assert!(!set.contains("short hair"));
    let candidates = [
        "long hair",
        "medium hair",
        "very long hair",
        "high twintails",
        "twintails",
        "low twintails",
        "single braid",
        "twin braids",
        "ponytail",
        "side ponytail",
        "high ponytail",
        "low ponytail",
        "braided hair",
        "updo",
    ];
    assert!(candidates.iter().any(|tag| set.contains(*tag)));
}

#[test]
fn hair_color_override() {
    let mut engine = new_engine();
    let weights = json!({"options": {"hair.color|blonde hair": 3}}).to_string();
    let result = roll(
        &mut engine,
        json!({
            "seed": 1740538225,
            "selected_roles": "firefly (honkai: star rail)",
            "lock_fields": "hair.color",
            "weights_json": weights,
        }),
    );
    let set = tag_set(&result);
    assert!(set.contains("blonde hair") && !set.contains("grey hair"));
}

#[test]
fn max_two_persons() {
    let mut engine = new_engine();
    let banned = [
        "3girls",
        "4girls",
        "5girls",
        "6+girls",
        "3boys",
        "group",
        "multiple girls",
        "multiple boys",
    ];
    for seed in 0..20 {
        let set = tag_set(&roll(&mut engine, json!({"seed": seed})));
        for tag in banned {
            assert!(!set.contains(tag), "出现超过 2 人的 tag {tag}");
        }
    }
}

#[test]
fn assemble() {
    let engine = new_engine();
    let cases = [
        (
            "1girl, solo",
            "red eyes, 1girl",
            "合并去重",
            "",
            "1girl, solo, red eyes",
        ),
        ("1girl, solo", "", "合并去重", "", "1girl, solo"),
        ("1girl, solo", "nude", "合并去重", "sfw", "1girl, solo"),
        ("1girl", "smile", "仅透传 main", "", "1girl"),
    ];
    for (main, supplement, mode, max_level, want) in cases {
        assert_eq!(engine.assemble(main, supplement, mode, max_level), want);
    }
}

#[test]
fn state_persistence() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-tmp/noobai-state-test");
    let _ = std::fs::remove_dir_all(&dir);
    let state_path = dir.join("state.json");
    let path_clone = state_path.clone();
    let mut engine = Engine::new(
        dataset(),
        State::default(),
        Some(Box::new(move |next: &State| save_state(&path_clone, next))),
    );
    let mut patch = Map::new();
    patch.insert("active_outfit".to_owned(), json!("maid_classic"));
    patch.insert("overrides".to_owned(), json!({"top": "white shirt"}));
    patch.insert("char_favorites".to_owned(), json!(["a", "a", "b"]));
    patch.insert("recent_chars".to_owned(), json!(["1", "2"]));
    engine.update_state(&patch).unwrap();
    let state = load_state(&state_path);
    assert_eq!(state.active_outfit, "maid_classic");
    assert_eq!(
        state.overrides.get("top").map(String::as_str),
        Some("white shirt")
    );
    assert_eq!(state.char_favorites, vec!["a", "b"]);
    assert_eq!(state.recent_chars.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn normalize_generation_settings_matches_go() {
    let mut loras = Vec::new();
    for i in 0..10 {
        loras.push(LoraRef {
            name: format!("lora{}", (b'a' + i) as char),
            strength: 9.0,
            clip_strength: -9.0,
            trigger_words: String::new(),
            auto_trigger: false,
            disabled: false,
        });
    }
    loras.push(LoraRef {
        name: "loraa".to_owned(),
        strength: 0.0,
        clip_strength: 0.0,
        trigger_words: String::new(),
        auto_trigger: false,
        disabled: false,
    });
    let settings = normalize_generation_settings(GenerationSettings {
        width: 100,
        height: 5000,
        steps: 0,
        cfg: -3.0,
        hires_scale: 9.0,
        hires_denoise: 3.0,
        repeat: 99,
        loras,
        ..GenerationSettings::zero()
    });
    let resolution = settings.resolution.as_ref().unwrap();
    assert_eq!((settings.width, settings.height), resolution.size());
    assert!(settings.width.min(settings.height) >= 256);
    assert!(settings.width.max(settings.height) <= 2048);
    assert_eq!(resolution.multiple % 8, 0);
    assert_eq!((settings.steps, settings.cfg), (28, 0.0));
    assert_eq!(settings.sampler, "euler_ancestral");
    assert_eq!(settings.scheduler, "normal");
    assert_eq!(settings.repeat, 12);
    assert_eq!((settings.hires_scale, settings.hires_denoise), (2.0, 1.0));
    assert_eq!(settings.loras.len(), 8);
    assert_eq!(
        (settings.loras[0].strength, settings.loras[0].clip_strength),
        (2.0, -2.0)
    );
}

#[test]
fn generation_settings_resolution_patch_and_migration() {
    let settings = parse_generation_patch(
        br#"{"resolution":{"aspectRatio":"3:4","megapixels":0.5,"multiple":12}}"#,
    )
    .unwrap();
    let resolution = settings.resolution.as_ref().unwrap();
    assert_eq!(resolution.aspect_ratio, RATIO_STANDARD_V);
    assert_eq!(resolution.megapixels, 0.5);
    assert_eq!(resolution.multiple, 16);
    assert_eq!((settings.width, settings.height), resolution.size());
    assert_eq!((settings.width, settings.height), (624, 832));

    let legacy = parse_generation_patch(br#"{"width":832,"height":1216}"#).unwrap();
    let resolution = legacy.resolution.as_ref().unwrap();
    assert_eq!(resolution.aspect_ratio, RATIO_PHOTO_V);
    assert_eq!(resolution.megapixels, 0.95);
    assert_eq!(resolution.multiple, 16);
    assert_eq!((legacy.width, legacy.height), (816, 1216));

    let huge = normalize_generation_settings(GenerationSettings {
        resolution: Some(ResolutionParams::new("2:3 (Portrait Photo)", 16.0, 16)),
        ..GenerationSettings::zero()
    });
    let resolution = huge.resolution.as_ref().unwrap();
    assert!(huge.width.max(huge.height) <= 2048);
    assert!(huge.width.min(huge.height) >= 256);
    assert_eq!(resolution.multiple % 8, 0);
    assert_eq!((huge.width, huge.height), resolution.size());
}

#[test]
fn disabled_lora_skipped() {
    let settings = GenerationSettings {
        checkpoint: "model.safetensors".to_owned(),
        loras: vec![
            LoraRef {
                name: "a.safetensors".to_owned(),
                strength: 1.0,
                clip_strength: 1.0,
                trigger_words: "styleA".to_owned(),
                auto_trigger: true,
                disabled: false,
            },
            LoraRef {
                name: "b.safetensors".to_owned(),
                strength: 1.0,
                clip_strength: 1.0,
                trigger_words: "styleB".to_owned(),
                auto_trigger: true,
                disabled: true,
            },
        ],
        ..Default::default()
    };
    let nodes = xyz_core::noobai::workflow::build_noobai_workflow(&settings, "1girl", "bad", 42);
    let loaders: Vec<_> = nodes
        .values()
        .filter(|n| n.class_type == "LoraLoader")
        .collect();
    assert_eq!(loaders.len(), 1);
    assert_ne!(loaders[0].inputs["lora_name"], "b.safetensors");
    let positive = xyz_core::noobai::workflow::apply_lora_triggers(&settings, "1girl");
    assert!(!positive.contains("styleB"));
    assert!(positive.contains("styleA"));
}

#[test]
fn gen_job_payload() {
    let job = xyz_core::noobai::state::GenJob::default();
    let raw = serde_json::to_string(&job.payload()).unwrap();
    assert!(!raw.is_empty() && raw != "null");
    assert!(raw.contains("\"images\":[]"));
}
