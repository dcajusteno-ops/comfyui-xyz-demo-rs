//! 成品自动修复（`repair.ts`）。

use std::collections::HashSet;

use super::characters::char_output_tag_set;
use super::levels::tag_level;
use super::pose_pack::POSE_PACK_NL;
use super::scenes::scene_random_variants;
use super::WardrobeData;

const STAND_TAGS: [&str; 2] = ["standing sex", "stand and carry"];
const LIE_TAGS: [&str; 3] = ["lying on stomach", "on all fours", "prone bone"];
const LOFI_TAGS: [&str; 3] = ["selfie", "webcam footage", "security camera footage"];
const PRO_DOF: [&str; 2] = ["focus on face", "depth of field, blurry background"];
const PUPIL_TAGS: [&str; 2] = ["heart-shaped pupils", "rolled back eyes"];
const MULTI_TAGS: [&str; 8] = [
    "multiple girls",
    "multiple boys",
    "2girls",
    "1boy",
    "hetero",
    "yuri",
    "orgy",
    "group sex",
];

pub fn field_tags(data: &WardrobeData, field_key: &str) -> HashSet<String> {
    let mut bag: HashSet<String> = HashSet::new();
    if let Some(field) = data.field(field_key) {
        for (_, en) in &field.opts {
            for raw in en.split(',') {
                let tag = raw.trim().to_lowercase();
                if !tag.is_empty() {
                    bag.insert(tag);
                }
            }
        }
    }
    bag
}

pub fn calibrated_tags(data: &WardrobeData) -> HashSet<String> {
    let mut bag: HashSet<String> = HashSet::new();
    for row in &data.overrides.level_demote {
        for raw in row.en.split(',') {
            let tag = raw.trim().to_lowercase();
            if !tag.is_empty() {
                bag.insert(tag);
            }
        }
    }
    bag
}

pub fn nl_sentences(data: &WardrobeData, extra: &[String]) -> HashSet<String> {
    let mut set: HashSet<String> = HashSet::new();
    for sub in data.term_hints.values() {
        for value in sub.values() {
            let text = value.trim().to_lowercase();
            if !text.is_empty() {
                set.insert(text);
            }
        }
    }
    for scene in &data.scenes.scenes {
        let mut bases: Vec<String> = Vec::new();
        let mut extras: Vec<String> = Vec::new();
        let base = scene.scene_nl.trim().to_lowercase();
        if !base.is_empty() {
            bases.push(base);
        }
        for pool in scene_random_variants(data, &scene.id) {
            for item in &pool.items {
                if let Some(nl) = &item.nl {
                    let nl = nl.trim().to_lowercase();
                    if !nl.is_empty() {
                        bases.push(nl);
                    }
                }
                if let Some(add) = &item.nl_extra {
                    let add = add.trim().to_lowercase();
                    if !add.is_empty() {
                        extras.push(add);
                    }
                }
            }
        }
        for text in &bases {
            set.insert(text.clone());
        }
        for add in &extras {
            set.insert(add.clone());
            for text in &bases {
                set.insert(format!("{text} {add}").trim().to_string());
            }
        }
        if scene.group == "pose" {
            for raw in POSE_PACK_NL {
                let t = raw.trim().to_lowercase();
                if t.is_empty() {
                    continue;
                }
                set.insert(t.clone());
                for b in &bases {
                    set.insert(format!("{b} {t}").trim().to_string());
                    for e in &extras {
                        set.insert(format!("{b} {e} {t}").trim().to_string());
                    }
                }
            }
        }
    }
    for raw in extra {
        let text = raw.trim().to_lowercase();
        if !text.is_empty() {
            set.insert(text);
        }
    }
    set
}

pub fn repair_tags(
    data: &WardrobeData,
    tags: &[String],
    lv: i64,
    extra_nl: &[String],
) -> (Vec<String>, Vec<String>) {
    let mut fixes: Vec<String> = Vec::new();
    let role_ok = char_output_tag_set(data);
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for raw in tags {
        let mut tag = raw.trim().to_lowercase();
        if tag.is_empty() {
            continue;
        }
        let before = tag.clone();
        if tag.contains('_') && !tag.contains("score_") && !role_ok.contains(&tag) {
            tag = tag
                .split(|c: char| c.is_whitespace() || c == '_')
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
        }
        if tag != before {
            fixes.push(format!("格式：`{before}` → `{tag}`"));
        }
        if !tag.is_empty() && !seen.contains(&tag) {
            seen.insert(tag.clone());
            out.push(tag);
        }
    }
    let calibrated = calibrated_tags(data);
    let nl = nl_sentences(data, extra_nl);
    let mut kept: Vec<String> = Vec::new();
    for tag in out {
        if !calibrated.contains(&tag) && nl.contains(&tag) {
            kept.push(tag);
            continue;
        }
        if tag_level(data, &tag) > lv && !calibrated.contains(&tag) {
            fixes.push(format!("档位：剔除超 {lv} 档的 `{tag}`"));
            continue;
        }
        kept.push(tag);
    }
    let mut out = kept;

    let drop =
        |out: &mut Vec<String>, fixes: &mut Vec<String>, pred: &dyn Fn(&str) -> bool, why: &str| {
            let hit: Vec<String> = out.iter().filter(|t| pred(t)).cloned().collect();
            if hit.is_empty() {
                return;
            }
            fixes.push(format!(
                "{why}：{}",
                hit.iter()
                    .map(|h| format!("`{h}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            out.retain(|t| !pred(t));
        };
    let replace = |out: &mut Vec<String>,
                   fixes: &mut Vec<String>,
                   old_tag: &str,
                   new_tag: &str,
                   why: &str| {
        if let Some(index) = out.iter().position(|t| t == old_tag) {
            if !out.iter().any(|t| t == new_tag) {
                out[index] = new_tag.to_string();
                fixes.push(format!("{why}：`{old_tag}` → `{new_tag}`"));
            } else {
                drop(
                    out,
                    fixes,
                    &|tag| tag == old_tag,
                    &format!("{why}（保留已有的新写法）"),
                );
            }
        }
    };

    if out
        .iter()
        .any(|t| t == "completely nude" || t == "nude with accessories only")
    {
        let outfit = field_tags(data, "outfit");
        drop(
            &mut out,
            &mut fixes,
            &|tag| outfit.contains(tag),
            "服装互斥（全裸）",
        );
    }
    if out.iter().any(|t| t == "pantyhose")
        && out.iter().any(|t| t == "bare feet" || t == "barefoot")
    {
        drop(
            &mut out,
            &mut fixes,
            &|tag| tag == "bare feet" || tag == "barefoot",
            "服装互斥（连裤袜与赤足）",
        );
    }
    if out.iter().any(|t| t == "blindfold") {
        drop(
            &mut out,
            &mut fixes,
            &|tag| PUPIL_TAGS.contains(&tag),
            "眼罩互斥（蒙眼无法呈现心形瞳/翻白眼）",
        );
        drop(
            &mut out,
            &mut fixes,
            &|tag| tag == "glasses",
            "眼罩互斥（眼罩与眼镜冲突）",
        );
    }
    if out.iter().any(|t| t == "solo") && out.iter().any(|t| MULTI_TAGS.contains(&t.as_str())) {
        drop(
            &mut out,
            &mut fixes,
            &|tag| tag == "solo",
            "数量互斥（solo 与多人标签冲突）",
        );
    }
    if out.iter().any(|t| t.contains("pov")) {
        drop(
            &mut out,
            &mut fixes,
            &|tag| tag == "full body",
            "视角互斥（POV 看不到自身全身）",
        );
    }
    if out.iter().any(|t| t == "from above") && out.iter().any(|t| t == "from below") {
        drop(
            &mut out,
            &mut fixes,
            &|tag| tag == "from below",
            "视角互斥（俯拍与仰拍同现）",
        );
    }
    if out.iter().any(|t| t == "from above") && out.iter().any(|t| t == "looking up") {
        replace(
            &mut out,
            &mut fixes,
            "looking up",
            "looking at viewer",
            "视角互斥（俯拍时的抬眼）",
        );
    }
    if out.iter().any(|t| t == "from below") && out.iter().any(|t| t == "looking down") {
        replace(
            &mut out,
            &mut fixes,
            "looking down",
            "looking at viewer",
            "视角互斥（仰拍时的垂眼）",
        );
    }
    if out.iter().any(|t| t == "facing away") && out.iter().any(|t| t == "looking at viewer") {
        drop(
            &mut out,
            &mut fixes,
            &|tag| tag == "looking at viewer",
            "视角互斥（背对却注视镜头）",
        );
    }
    if out.iter().any(|t| LOFI_TAGS.contains(&t.as_str()))
        && out.iter().any(|t| PRO_DOF.contains(&t.as_str()))
    {
        drop(
            &mut out,
            &mut fixes,
            &|tag| PRO_DOF.contains(&tag),
            "设备与画质（低画质设备不配专业景深效果）",
        );
    }
    if out.iter().any(|t| STAND_TAGS.contains(&t.as_str()))
        && out.iter().any(|t| LIE_TAGS.contains(&t.as_str()))
    {
        drop(
            &mut out,
            &mut fixes,
            &|tag| LIE_TAGS.contains(&tag),
            "体位互斥（站立性行为与俯卧体态矛盾）",
        );
    }
    let mut final_tags: Vec<String> = Vec::new();
    let mut seen2: HashSet<String> = HashSet::new();
    for tag in out {
        if seen2.insert(tag.clone()) {
            final_tags.push(tag);
        }
    }
    (final_tags, fixes)
}
