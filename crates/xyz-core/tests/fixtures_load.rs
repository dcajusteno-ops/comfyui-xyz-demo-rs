//! S0.4 夹具加载测试：确认移植到 `tests/fixtures/` 的源项目夹具可被 Rust 侧解析，
//! 并锁定关键规模（造型台 201 对拍 = parity 121 + parity-random 80）。
//! 夹具来源与映射见 `docs/FIXTURE_INVENTORY.md`。

use std::fs;
use std::path::PathBuf;

use serde_json::Value;

fn fixture(rel: &str) -> Value {
    let path: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(rel);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("读取夹具失败 {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("解析夹具失败 {}: {e}", path.display()))
}

fn obj_len(v: &Value) -> usize {
    v.as_object().expect("应为 JSON 对象").len()
}

#[test]
fn wardrobe_parity_fixtures_total_201_cases() {
    let parity = fixture("wardrobe/parity.json");
    let random = fixture("wardrobe/parity-random.json");
    let a = parity["cases"].as_array().expect("parity.cases 应为数组");
    let b = random["cases"]
        .as_array()
        .expect("parity-random.cases 应为数组");
    assert_eq!(a.len(), 121, "parity.json 用例数");
    assert_eq!(b.len(), 80, "parity-random.json 用例数");
    assert_eq!(a.len() + b.len(), 201, "造型台对拍总数");

    let first = &a[0];
    assert!(first["id"].is_string());
    assert!(first["input"].is_object());
    let expect = first["expect"].as_object().expect("expect 应为对象");
    for key in ["text", "tags", "state", "dropped", "level_num"] {
        assert!(expect.contains_key(key), "expect 缺少字段 {key}");
    }
}

#[test]
fn wardrobe_data_fixtures_load() {
    let option_levels = fixture("wardrobe/option-levels.json");
    let role_levels = fixture("wardrobe/role-levels.json");
    let tag_levels = fixture("wardrobe/tag-levels.json");
    assert_eq!(obj_len(&option_levels), 1139, "option-levels 选项数");
    assert_eq!(obj_len(&role_levels), 2462, "role-levels 角色数");
    assert_eq!(obj_len(&tag_levels), 1177, "tag-levels 标签数");

    let scene_cases = fixture("wardrobe/scene-cases.json");
    assert_eq!(scene_cases["scenes"].as_array().map(Vec::len), Some(782));
    assert_eq!(scene_cases["trim"].as_array().map(Vec::len), Some(3));
    assert_eq!(scene_cases["split"].as_array().map(Vec::len), Some(3));

    let core_cases = fixture("wardrobe/core-cases.json");
    assert_eq!(core_cases["sanitize"].as_array().map(Vec::len), Some(12));
    assert_eq!(core_cases["repair"].as_array().map(Vec::len), Some(8));
    assert_eq!(core_cases["collect"].as_array().map(Vec::len), Some(3));

    let char_style = fixture("wardrobe/char-style-cases.json");
    for key in [
        "rolePoolCounts",
        "rolePoolHead",
        "pickRoles",
        "headcount",
        "selected",
        "hair",
        "hairApply",
        "feat",
        "style",
        "colorize",
    ] {
        assert!(char_style.get(key).is_some(), "char-style-cases 缺少 {key}");
    }
}

#[test]
fn workflow_fixtures_load() {
    let highres = fixture("workflows/highres_fix_v1.json");
    assert_eq!(highres["nodes"].as_array().map(Vec::len), Some(53));
    assert_eq!(highres["links"].as_array().map(Vec::len), Some(49));
    assert!(highres["id"].is_string());

    let noob = fixture("workflows/noob_fix.json");
    assert!(obj_len(&noob) > 10, "noob_fix.json 应为节点映射");
}

#[test]
fn multi_template_fixture_loads() {
    let multi = fixture("multi/multiTemplate.json");
    assert_eq!(multi["version"], "1.1.0");
    assert_eq!(multi["canvas"]["width"], 1024);
    assert_eq!(multi["canvas"]["height"], 1024);
    assert_eq!(multi["characters"].as_array().map(Vec::len), Some(8));
}

/// S2.16 造型台实现后启用：对 201 条夹具逐条比对 `draw()` 输出（text/tags/state/dropped/level_num）。
#[test]
#[ignore = "S2.16 造型台 draw() 实现后启用：201 条对拍"]
fn wardrobe_parity_201_placeholder() {
    let parity = fixture("wardrobe/parity.json");
    let random = fixture("wardrobe/parity-random.json");
    let total = parity["cases"].as_array().map(Vec::len).unwrap_or(0)
        + random["cases"].as_array().map(Vec::len).unwrap_or(0);
    assert_eq!(total, 201);
    unimplemented!("S2.16：xyz-core::wardrobe::draw 对拍 201 条夹具");
}
