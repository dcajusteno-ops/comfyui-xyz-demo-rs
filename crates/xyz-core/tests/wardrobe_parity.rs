//! 造型台 201 例对拍：`parity.json` + `parity-random.json` 的
//! `text` / `tags` / `level_num` / `dropped` / `state` 全等。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;
use xyz_core::wardrobe::draw::{draw, DrawInput};
use xyz_core::wardrobe::WardrobeData;

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/dist/data/wardrobe")
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wardrobe")
}

fn load_cases() -> Vec<Value> {
    let mut cases: Vec<Value> = Vec::new();
    for name in ["parity.json", "parity-random.json"] {
        let text = std::fs::read_to_string(fixtures_dir().join(name))
            .unwrap_or_else(|e| panic!("read {name}: {e}"));
        let doc: Value =
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {name}: {e}"));
        cases.extend(
            doc["cases"]
                .as_array()
                .unwrap_or_else(|| panic!("{name}: cases"))
                .iter()
                .cloned(),
        );
    }
    cases
}

fn state_diff(got: &Value, want: &Value) -> Vec<String> {
    let mut diffs: Vec<String> = Vec::new();
    let (Some(g), Some(w)) = (got.as_object(), want.as_object()) else {
        return vec![format!("state type: got {got} want {want}")];
    };
    let mut keys: BTreeSet<&String> = BTreeSet::new();
    keys.extend(g.keys());
    keys.extend(w.keys());
    for key in keys {
        match (g.get(key), w.get(key)) {
            (Some(gv), Some(wv)) if gv == wv => {}
            (gv, wv) => diffs.push(format!(
                "state[{key}]: got {} want {}",
                gv.map(|v| v.to_string())
                    .unwrap_or_else(|| "<missing>".to_string()),
                wv.map(|v| v.to_string())
                    .unwrap_or_else(|| "<missing>".to_string()),
            )),
        }
    }
    diffs
}

#[test]
fn parity_201_cases() {
    let data = WardrobeData::load(&data_dir()).expect("load wardrobe data");
    let cases = load_cases();
    assert_eq!(cases.len(), 201, "夹具数量应为 201");
    let mut failures: Vec<String> = Vec::new();
    for case in &cases {
        let id = case["id"].as_str().unwrap_or("?");
        let input: DrawInput = match serde_json::from_value(case["input"].clone()) {
            Ok(v) => v,
            Err(e) => {
                failures.push(format!("[{id}] input parse: {e}"));
                continue;
            }
        };
        let result = draw(&data, &input);
        let expect = &case["expect"];
        let mut diffs: Vec<String> = Vec::new();
        let want_text = expect["text"].as_str().unwrap_or("");
        if result.text != want_text {
            diffs.push(format!("text: got {:?} want {:?}", result.text, want_text));
        }
        let got_tags: Vec<String> = result.tags.clone();
        let want_tags: Vec<String> = expect["tags"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        if got_tags != want_tags {
            diffs.push(format!("tags: got {got_tags:?} want {want_tags:?}"));
        }
        let want_level = expect["level_num"].as_i64().unwrap_or(-1);
        if result.level_num != want_level {
            diffs.push(format!(
                "level_num: got {} want {}",
                result.level_num, want_level
            ));
        }
        let want_dropped: Vec<String> = expect["dropped"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        if result.dropped != want_dropped {
            diffs.push(format!(
                "dropped: got {:?} want {:?}",
                result.dropped, want_dropped
            ));
        }
        let got_state = result.state.to_value();
        if got_state != expect["state"] {
            diffs.extend(state_diff(&got_state, &expect["state"]));
        }
        if !diffs.is_empty() {
            failures.push(format!("[{id}] {}", diffs.join(" | ")));
        }
    }
    if !failures.is_empty() {
        let shown: Vec<String> = failures.iter().take(10).cloned().collect();
        panic!(
            "{} / {} cases failed:\n{}",
            failures.len(),
            cases.len(),
            shown.join("\n")
        );
    }
}

#[test]
#[ignore]
fn debug_case() {
    let data = WardrobeData::load(&data_dir()).expect("load wardrobe data");
    let cases = load_cases();
    let id = std::env::var("CASE_ID").unwrap_or_else(|_| "sfw_0_default".to_string());
    let case = cases
        .iter()
        .find(|c| c["id"].as_str() == Some(id.as_str()))
        .expect("case");
    let input: DrawInput = serde_json::from_value(case["input"].clone()).unwrap();
    let result = draw(&data, &input);
    for item in &result.report.drawn {
        println!(
            "{} {} {} {} {}",
            item.field, item.zh, item.en, item.level, item.weight
        );
    }
    println!("--- notes");
    for n in &result.notes {
        println!("{n}");
    }
    println!("--- state");
    println!(
        "{}",
        serde_json::to_string_pretty(&result.state.to_value()).unwrap()
    );
}
