//! 造型台主抽取管线（`draw.ts`）。

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::characters::{
    appearance_for, apply_appearance, apply_hair_style, apply_selected_roles, blocked_by_weight,
    char_feat_for, count_has_partner, count_is_group, count_satisfies, expand_roles,
    feat_goes_body, forced_sex_count_target, girl_count_for, hair_style_for,
    has_forced_sex_content, is_char_appear_field, is_yuri_count, outfit_item, parse_selected_roles,
    pick_duo_partner, pick_random_roles, role_short, strip_role_works, term_hint_text,
    GROUP_ONLY_TAGS, HAIR_LEN_TAGS, HAIR_PICK_AUTO, HAIR_STYLE_FIELDS, HAIR_TIE_TAGS,
    PARTNER_GATED_FIELDS, SEX_CONTENT_FIELDS, SOLO_OK_PARTNER_OPTS, TOY_THEME_OPTS, TOY_YURI,
    YURI_TOY_TAGS,
};
use super::collect::collect;
use super::duo::{duo_appearance_text, duo_feat_text, duo_outfit_text};
use super::levels::{
    canon_level, effective_level, eligible_options, field_by_key, field_value_num,
    level_key_for_num, option_level, tag_level,
};
use super::link::{bans_for, bias_for, hand_slot, hand_slot_state};
use super::near::{near_slim_profile, slim_weights_for_near};
use super::nsfw::{level_label, resolve_level};
use super::outfit_library::{effective_outfit, resolve_library_pick, LibraryPick, LibraryState};
use super::outfit_style::{
    allowed_outfit, colorize, field_option_bias, layer_bias, resolve_choice, style_bans,
    style_bias, swim_outfits,
};
use super::outfit_triplet::GARMENT_FIELDS;
use super::pose_pack::{pose_level_pack, pose_nl_resync};
use super::repair::repair_tags;
use super::rng::{clamp_prob, derive_seed, py_round, WardrobeRandom};
use super::sanitize::sanitize;
use super::scene_clothing::{scene_clothing_is_subject, state_is_nude, strip_scene_clothing};
use super::scenes::{
    apply_bans, apply_preset, canon, canon_pool_for_draw, pinned_scene_id, scene_level_layered,
    scene_place, scene_says_no_role, tag_cap_for, tag_window, trim_to_cap,
};
use super::skin_moisture::strip_skin_moisture;
use super::slots::field_slot;
use super::weights::{
    empty_weights, enforce_option_mutex, field_weight, forced_option_pool, option_weight,
    parse_weights, section_weight, swept_zero_weight, tuned_weight_fields, validate_weights,
    weight_stats, weighted_pick, WardrobeWeights, DEFAULT_BASE_PROB, WEIGHT_MAX,
};
use super::{
    add_dynamic_list, state_dynamic_list, state_forced_keys, state_num, state_push_forced,
    state_set, state_set_bool, state_set_list, state_set_num, state_str, state_str_list,
    state_truthy, Field, StateMap, WardrobeData,
};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DrawInput {
    pub level: Option<String>,
    pub seed: Option<i64>,
    #[serde(alias = "baseProb")]
    pub base_prob: Option<f64>,
    pub weights: Option<Value>,
    #[serde(alias = "enabledSections")]
    pub enabled_sections: Option<Vec<String>>,
    pub locks: Option<Vec<String>>,
    #[serde(alias = "tagCap")]
    pub tag_cap: Option<Value>,
    pub forced: Option<BTreeMap<String, String>>,
    #[serde(alias = "forceRole")]
    pub force_role: Option<String>,
    #[serde(alias = "extraBody")]
    pub extra_body: Option<String>,
    #[serde(alias = "maxRetry")]
    pub max_retry: Option<i64>,
    #[serde(alias = "appearanceFollow")]
    pub appearance_follow: Option<bool>,
    #[serde(alias = "selectedRoles")]
    pub selected_roles: Option<Value>,
    #[serde(alias = "bigBreasts")]
    pub big_breasts: Option<bool>,
    #[serde(alias = "breastSize")]
    pub breast_size: Option<String>,
    #[serde(alias = "roleWorks")]
    pub role_works: Option<Value>,
    #[serde(alias = "outfitStyle")]
    pub outfit_style: Option<String>,
    #[serde(alias = "roleFavOnly")]
    pub role_fav_only: Option<bool>,
    #[serde(alias = "hairFollow")]
    pub hair_follow: Option<bool>,
    #[serde(alias = "hairPicks")]
    pub hair_picks: Option<BTreeMap<String, String>>,
    #[serde(alias = "rolePick")]
    pub role_pick: Option<bool>,
    #[serde(alias = "scenePick")]
    pub scene_pick: Option<bool>,
    #[serde(alias = "duoRoleFill")]
    pub duo_role_fill: Option<bool>,
    #[serde(alias = "drySkinFilter")]
    pub dry_skin_filter: Option<bool>,
    #[serde(alias = "drySkinGroups")]
    pub dry_skin_groups: Option<String>,
    #[serde(alias = "drySkinTags")]
    pub dry_skin_tags: Option<String>,
    #[serde(alias = "pickPoolMode")]
    pub pick_pool_mode: Option<String>,
    #[serde(alias = "pickPoolIds")]
    pub pick_pool_ids: Option<String>,
    pub favorites: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawnItem {
    pub field: String,
    pub zh: String,
    pub en: String,
    pub level: i64,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DrawReport {
    pub over_level: bool,
    pub over_fields: Vec<String>,
    pub notes: Vec<String>,
    pub drawn: Vec<DrawnItem>,
    pub dropped: Vec<String>,
    pub seeded: bool,
    pub repaired: Vec<String>,
    pub role_full: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DrawResult {
    pub text: String,
    pub state: StateMap,
    pub level: String,
    pub level_num: i64,
    pub level_label: String,
    pub cap: usize,
    pub report: DrawReport,
    pub notes: Vec<String>,
    pub dropped: Vec<String>,
    pub tags: Vec<String>,
}

type Pick3 = (String, String, i64);
type Drawn5 = (String, String, String, i64, f64);

const LEVEL_FLOOR_ORDER: [&str; 11] = [
    "n_act",
    "n_pos",
    "n_orgasm",
    "n_cum",
    "n_theme",
    "pose_risque",
    "n_exposure",
    "n_state",
    "n_body",
    "n_fabric",
    "cloth_state_sfw",
];

const POSE_WEIGHT_FIELDS: [&str; 10] = [
    "pose_base",
    "arms_hands",
    "action",
    "pose_risque",
    "n_act",
    "n_pos",
    "n_orgasm",
    "n_cum",
    "n_fluid",
    "n_theme",
];

fn forced_pose_weight_fields(data: &WardrobeData, weights: &WardrobeWeights) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in POSE_WEIGHT_FIELDS {
        if let Some(field) = data.field(key) {
            if field
                .opts
                .iter()
                .any(|(_, en)| option_weight(weights, key, en) >= WEIGHT_MAX)
            {
                out.push(key.to_string());
            }
        }
    }
    out
}

fn forced_pose_level(data: &WardrobeData, weights: &WardrobeWeights) -> i64 {
    let mut need = 0;
    for key in POSE_WEIGHT_FIELDS {
        if let Some(field) = data.field(key) {
            for (_, en) in &field.opts {
                if option_weight(weights, key, en) >= WEIGHT_MAX {
                    need = need.max(option_level(data, key, en));
                }
            }
        }
    }
    need
}

fn user_pinned_scene(
    weights: &WardrobeWeights,
    forced: &BTreeMap<String, String>,
    locks: &HashSet<String>,
) -> bool {
    if forced.contains_key("n_canon") {
        return true;
    }
    if locks.contains("n_canon") {
        return true;
    }
    weights
        .options
        .get("n_canon")
        .map(|bag| bag.values().any(|v| *v >= WEIGHT_MAX))
        .unwrap_or(false)
}

pub fn apply_count_toy_rule(
    data: &WardrobeData,
    state: &mut StateMap,
    lv: i64,
    weights: &WardrobeWeights,
) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    let count = state_str(state, "count");
    let sex_going = !state_str(state, "n_act").is_empty() || !state_str(state, "n_pos").is_empty();
    let forced_keys = state_forced_keys(state);
    let current = state_str(state, "n_theme").trim().to_lowercase();
    if is_yuri_count(&count) {
        if !sex_going {
            return notes;
        }
        if TOY_THEME_OPTS.contains(&current.as_str()) {
            return notes;
        }
        if forced_keys.contains("n_theme") {
            return notes;
        }
        if blocked_by_weight(data, weights, "n_theme") {
            return notes;
        }
        if option_level(data, "n_theme", TOY_YURI) > lv {
            return notes;
        }
        state_set(state, "n_theme", TOY_YURI);
        state_set_bool(state, "_toy_rule", true);
        notes.push(format!(
            "双女正戏 → 补穿戴式道具 `{TOY_YURI}`（没有对方，用穿戴式才立得住）"
        ));
    } else if count_has_partner(&count) {
        if !TOY_THEME_OPTS.contains(&current.as_str()) {
            return notes;
        }
        if forced_keys.contains("n_theme") {
            notes.push(format!(
                "⚠️ 一男一女正戏但「主题元素」点名了 `{current}` —— 显式指令优先，保留（画面会同时有道具）"
            ));
        } else {
            state_set(state, "n_theme", "");
            notes.push(format!("一男一女 → 清空穿戴式道具 `{current}`（不需要）"));
        }
    } else if YURI_TOY_TAGS.contains(&current.as_str()) {
        if forced_keys.contains("n_theme") {
            notes.push(format!(
                "⚠️ 单人/群交但点名了 `{current}` —— 显式指令优先，保留"
            ));
        } else {
            state_set(state, "n_theme", "");
            notes.push(format!(
                "单人/群交 → 清空 `{current}`（穿戴式需要另一名女性承受）"
            ));
        }
    }
    notes
}

fn rand_f64() -> f64 {
    WardrobeRandom::unseeded().random()
}

fn rand_seed31() -> i64 {
    (rand_f64() * 0x3fff_ffff as f64).floor() as i64 + 1
}

fn lab(field: &Field, key: &str) -> String {
    if field.lab.is_empty() {
        key.to_string()
    } else {
        field.lab.clone()
    }
}

fn state_lib_pick(state: &StateMap) -> Option<LibraryPick> {
    state
        .get("_lib_pick")
        .and_then(|v| serde_json::from_value::<LibraryPick>(v.clone()).ok())
}

struct DrawCtx<'a> {
    data: &'a WardrobeData,
    weights: &'a WardrobeWeights,
    lv: i64,
    locks: &'a HashSet<String>,
    forced: &'a BTreeMap<String, String>,
    enabled: &'a HashSet<String>,
    role_pick: bool,
    scene_pick: bool,
    outfit_style: &'a str,
    pinned_place: String,
    block_auto_scene: bool,
    forced_pose_fields: &'a [String],
    scene_coin: f64,
    seed: Option<i64>,
    appearance_follow: bool,
    hair_follow: bool,
    hair_picks: &'a BTreeMap<String, String>,
    works_filter: &'a [String],
    works_resolved: &'a [String],
    role_fav_only: bool,
    favorites: &'a [String],
    favorites_count: usize,
    selected_roles: &'a [String],
    force_role: &'a str,
    duo_role_fill: bool,
    breast_size: &'a str,
    big_breasts: bool,
    lib: &'a LibraryState,
}

fn one_pass(
    ctx: &DrawCtx,
    outer_state: &StateMap,
    pass_rng: &WardrobeRandom,
    eff_p: f64,
    variant_pick: Option<f64>,
    variant_seed: i64,
) -> (StateMap, Vec<Drawn5>, Vec<String>) {
    let data = ctx.data;
    let weights = ctx.weights;
    let lv = ctx.lv;
    let locks = ctx.locks;
    let forced = ctx.forced;
    let enabled = ctx.enabled;
    let role_pick = ctx.role_pick;
    let outfit_style = ctx.outfit_style;
    let mut pass_rng = pass_rng.clone();
    let mut pre_rng = pass_rng.clone();
    let skip_fields: HashSet<&str> = if has_forced_sex_content(data, weights) {
        ["action", "emotion"].into_iter().collect()
    } else {
        HashSet::new()
    };
    let mut st = StateMap::new();
    let mut dr: Vec<Drawn5> = Vec::new();
    let mut nt: Vec<String> = Vec::new();
    let mut pre: BTreeMap<String, Pick3> = BTreeMap::new();
    let tuned = tuned_weight_fields(weights);
    let pinned_place = ctx.pinned_place.clone();
    let anchor_st = |s: &StateMap| -> StateMap {
        if pinned_place.is_empty() || state_str(s, "place") == pinned_place {
            s.clone()
        } else {
            let mut c = s.clone();
            state_set(&mut c, "place", &pinned_place);
            c
        }
    };

    // prePlace
    {
        let key = "place";
        if let Some((section, field)) = field_by_key(data, key) {
            if enabled.contains(section) && !locks.contains(key) {
                if let Some(en) = forced.get(key) {
                    let zh = field
                        .opts
                        .iter()
                        .find(|(_, e)| e == en)
                        .map(|(zh, _)| zh.clone())
                        .unwrap_or_else(|| en.clone());
                    pre.insert(
                        key.to_string(),
                        (zh, en.clone(), option_level(data, key, en)),
                    );
                    state_set(&mut st, key, en);
                } else {
                    let sw = section_weight(weights, section);
                    let fw = field_weight(weights, key);
                    if sw > 0.0 && fw > 0.0 {
                        let pool = eligible_options(data, key, lv);
                        if !pool.is_empty() {
                            let forced_pool = if role_pick && is_char_appear_field(key) {
                                Vec::new()
                            } else {
                                forced_option_pool(&pool, |it| it.1.as_str(), key, weights)
                            };
                            let take = if field.req
                                || fw >= WEIGHT_MAX
                                || !forced_pool.is_empty()
                                || tuned.contains(key)
                            {
                                true
                            } else {
                                pass_rng.random() < clamp_prob(eff_p * sw * fw)
                            };
                            if take {
                                let src = if forced_pool.is_empty() {
                                    &pool
                                } else {
                                    &forced_pool
                                };
                                let pick = weighted_pick(&mut pass_rng, src, |it| {
                                    option_weight(weights, key, &it.1)
                                        * sw
                                        * fw
                                        * field_option_bias(data, key, outfit_style, &it.1)
                                });
                                if let Some(pick) = pick {
                                    pre.insert(key.to_string(), pick.clone());
                                    state_set(&mut st, key, &pick.1);
                                    if !forced_pool.is_empty() {
                                        state_push_forced(&mut st, key, &pick.0, &pick.1);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // preOutfit
    for key in ["outfit", "top", "bottom"] {
        if st.contains_key(key) || locks.contains(key) {
            continue;
        }
        let Some((section, field)) = field_by_key(data, key) else {
            continue;
        };
        if !enabled.contains(section) {
            continue;
        }
        if let Some(en) = forced.get(key) {
            let zh = field
                .opts
                .iter()
                .find(|(_, e)| e == en)
                .map(|(zh, _)| zh.clone())
                .unwrap_or_else(|| en.clone());
            pre.insert(
                key.to_string(),
                (zh, en.clone(), option_level(data, key, en)),
            );
            state_set(&mut st, key, en);
            continue;
        }
        let sw = section_weight(weights, section);
        let fw = field_weight(weights, key);
        if sw <= 0.0 || fw <= 0.0 {
            continue;
        }
        let mut pool = eligible_options(data, key, lv);
        let forced_pool = if role_pick && is_char_appear_field(key) {
            Vec::new()
        } else {
            forced_option_pool(&pool, |it| it.1.as_str(), key, weights)
        };
        let ast = if key == "outfit" {
            anchor_st(&st)
        } else {
            st.clone()
        };
        if forced_pool.is_empty() {
            if key == "outfit" {
                pool = allowed_outfit(data, pool, outfit_style);
            }
            let sbans = style_bans(data, &ast, key, outfit_style);
            if !sbans.is_empty() {
                let kept: Vec<super::RoleOption> = pool
                    .iter()
                    .filter(|it| !sbans.contains(&it.1))
                    .cloned()
                    .collect();
                if !kept.is_empty() && kept.len() != pool.len() {
                    if key == "outfit" {
                        let swim = swim_outfits(data);
                        let n_swim = pool
                            .iter()
                            .filter(|it| sbans.contains(&it.1) && swim.contains(&it.1))
                            .count();
                        if n_swim > 0 && !pinned_place.is_empty() {
                            nt.push(format!(
                                "场景锚点（{pinned_place}）→ 整套服装剔除 {n_swim} 项泳装（非泳装场景硬禁）"
                            ));
                        }
                    }
                    pool = kept;
                } else if !kept.is_empty() {
                    pool = kept;
                }
            }
        }
        if pool.is_empty() {
            continue;
        }
        let lb = layer_bias(data, &st, key, outfit_style);
        let take =
            if field.req || fw >= WEIGHT_MAX || !forced_pool.is_empty() || tuned.contains(key) {
                true
            } else {
                let r = pre_rng.random();
                r < clamp_prob(eff_p * sw * fw * lb)
            };
        if !take {
            continue;
        }
        let src = if forced_pool.is_empty() {
            &pool
        } else {
            &forced_pool
        };
        let pick = weighted_pick(&mut pre_rng, src, |it| {
            option_weight(weights, key, &it.1)
                * sw
                * fw
                * style_bias(data, &ast, key, &it.1, outfit_style)
        });
        let Some(pick) = pick else {
            continue;
        };
        pre.insert(key.to_string(), pick.clone());
        state_set(&mut st, key, &pick.1);
        if !forced_pool.is_empty() {
            state_push_forced(&mut st, key, &pick.0, &pick.1);
        }
    }

    // preHands
    for key in ["arms_hands", "pose_risque"] {
        if st.contains_key(key) || locks.contains(key) {
            continue;
        }
        let Some((section, field)) = field_by_key(data, key) else {
            continue;
        };
        if !enabled.contains(section) {
            continue;
        }
        if let Some(en) = forced.get(key) {
            let zh = field
                .opts
                .iter()
                .find(|(_, e)| e == en)
                .map(|(zh, _)| zh.clone())
                .unwrap_or_else(|| en.clone());
            pre.insert(
                key.to_string(),
                (zh, en.clone(), option_level(data, key, en)),
            );
            state_set(&mut st, key, en);
            continue;
        }
        let sw = section_weight(weights, section);
        let fw = field_weight(weights, key);
        if sw <= 0.0 || fw <= 0.0 {
            continue;
        }
        let mut pool = eligible_options(data, key, lv);
        if pool.is_empty() {
            continue;
        }
        let forced_pool = if role_pick && is_char_appear_field(key) {
            Vec::new()
        } else {
            forced_option_pool(&pool, |it| it.1.as_str(), key, weights)
        };
        let bans: HashSet<String> = if !forced_pool.is_empty() {
            HashSet::new()
        } else {
            let mut b = bans_for(data, &st, key);
            b.extend(style_bans(data, &st, key, outfit_style));
            b
        };
        if !bans.is_empty() {
            let kept: Vec<super::RoleOption> = pool
                .iter()
                .filter(|it| !bans.contains(&it.1))
                .cloned()
                .collect();
            if !kept.is_empty() && kept.len() != pool.len() {
                nt.push(format!(
                    "上肢单槽：{} 剔除 {} 项（手已被占用）",
                    lab(field, key),
                    pool.len() - kept.len()
                ));
                pool = kept;
            }
        }
        let take =
            if field.req || fw >= WEIGHT_MAX || !forced_pool.is_empty() || tuned.contains(key) {
                true
            } else {
                let r = pre_rng.random();
                r < clamp_prob(eff_p * sw * fw * layer_bias(data, &st, key, outfit_style))
            };
        if !take {
            continue;
        }
        let src = if forced_pool.is_empty() {
            &pool
        } else {
            &forced_pool
        };
        let pick = weighted_pick(&mut pre_rng, src, |it| {
            option_weight(weights, key, &it.1)
                * sw
                * fw
                * bias_for(data, &st, key, &it.1)
                * style_bias(data, &st, key, &it.1, outfit_style)
                * field_option_bias(data, key, outfit_style, &it.1)
        });
        let Some(pick) = pick else {
            continue;
        };
        pre.insert(key.to_string(), pick.clone());
        state_set(&mut st, key, &pick.1);
        if !forced_pool.is_empty() {
            state_push_forced(&mut st, key, &pick.0, &pick.1);
        }
    }

    for section in &data.pools.sections {
        if !enabled.contains(&section.id) {
            continue;
        }
        let sw = section_weight(weights, &section.id);
        if sw <= 0.0 {
            continue;
        }
        for field in &section.fields {
            let key = field.key.as_str();
            if key == "role" {
                continue;
            }
            if locks.contains(key) {
                continue;
            }
            if skip_fields.contains(key) {
                if !state_truthy(&st, "_action_muted") {
                    state_set_bool(&mut st, "_action_muted", true);
                    nt.push("动作优先：已点名性行为/主题 → 本次不随机抽「动态动作」与「情绪」（日常动作词会压掉点名的动作）".to_string());
                }
                continue;
            }
            if let Some(p) = pre.get(key) {
                state_set(&mut st, key, &p.1);
                dr.push((
                    key.to_string(),
                    p.0.clone(),
                    p.1.clone(),
                    p.2,
                    option_weight(weights, key, &p.1),
                ));
                continue;
            }
            if let Some(en) = forced.get(key) {
                state_set(&mut st, key, en);
                continue;
            }
            if field.kind == "text" || field.opts.is_empty() {
                continue;
            }
            let fw = field_weight(weights, key);
            if fw <= 0.0 {
                continue;
            }
            let mut pool = eligible_options(data, key, lv);
            if SEX_CONTENT_FIELDS.contains(&key) && !state_truthy(&st, "_sex_count_fix") {
                state_set_bool(&mut st, "_sex_count_fix", true);
                let target = forced_sex_count_target(data, weights);
                let current = state_str(&st, "count");
                let count_forced = state_forced_keys(&st).contains("count");
                let cur_ok = count_forced || count_satisfies(&current, &target);
                if !target.is_empty() && !cur_ok {
                    if count_forced {
                        nt.push(format!(
                            "⚠️ 性行为已点名必现，但人数被点名成 `{current}` —— 两者矛盾，本次按人数走（性行为可能立不起来）"
                        ));
                    } else {
                        state_set(&mut st, "count", &target);
                        nt.push(format!(
                            "性行为已点名必现 → 人数由 `{}` 抬到 `{target}`",
                            if current.is_empty() {
                                "(空)"
                            } else {
                                current.as_str()
                            }
                        ));
                    }
                }
            }
            if PARTNER_GATED_FIELDS.contains(&key)
                && ctx.selected_roles.is_empty()
                && ctx.force_role.is_empty()
                && !count_has_partner(&state_str(&st, "count"))
            {
                let kept: Vec<super::RoleOption> = pool
                    .iter()
                    .filter(|it| {
                        SOLO_OK_PARTNER_OPTS.contains(&it.1.trim().to_lowercase().as_str())
                    })
                    .cloned()
                    .collect();
                if kept.len() != pool.len() {
                    nt.push(format!(
                        "人数相容：{} 剔除 {} 项需要伴侣的选项（当前 solo）",
                        lab(field, key),
                        pool.len() - kept.len()
                    ));
                    pool = kept;
                }
                if pool.is_empty() {
                    continue;
                }
            }
            let toy_named = pool.iter().any(|it| {
                option_weight(weights, key, &it.1) >= WEIGHT_MAX
                    && YURI_TOY_TAGS.contains(&it.1.trim().to_lowercase().as_str())
            });
            if key == "n_theme" && !toy_named && !is_yuri_count(&state_str(&st, "count")) {
                let kept: Vec<super::RoleOption> = pool
                    .iter()
                    .filter(|it| !YURI_TOY_TAGS.contains(&it.1.trim().to_lowercase().as_str()))
                    .cloned()
                    .collect();
                if kept.len() != pool.len() {
                    let cur = state_str(&st, "count");
                    nt.push(format!(
                        "穿戴式只在双女里抽取：{} 剔除 {} 项（当前 {}）",
                        lab(field, key),
                        pool.len() - kept.len(),
                        if cur.is_empty() {
                            "(空)"
                        } else {
                            cur.as_str()
                        }
                    ));
                    pool = kept;
                }
                if pool.is_empty() {
                    continue;
                }
            }
            if key == "outfit" {
                pool = allowed_outfit(data, pool, outfit_style);
            }
            if key == "n_canon" {
                if ctx.block_auto_scene {
                    if !state_truthy(&st, "_auto_scene_skipped") {
                        state_set_bool(&mut st, "_auto_scene_skipped", true);
                        let labels = ctx
                            .forced_pose_fields
                            .iter()
                            .map(|k| {
                                data.field(k)
                                    .map(|f| lab(f, k))
                                    .unwrap_or_else(|| k.clone())
                            })
                            .collect::<Vec<_>>()
                            .join("、");
                        nt.push(format!(
                            "已点名 {labels}（权重 3.0）→ 本次不自动套场景（自动场景的人数/闭麦/写死值会覆盖点名项；要场景请在面板显式套用）"
                        ));
                    }
                    continue;
                }
                pool = canon_pool_for_draw(data, &pool, lv, weights);
                let (layered, note) = scene_level_layered(data, &pool, lv, weights, ctx.scene_coin);
                pool = layered;
                if let Some(note) = note {
                    nt.push(note);
                }
            }
            if pool.is_empty() {
                continue;
            }
            let bst = if key == "outfit" {
                anchor_st(&st)
            } else {
                st.clone()
            };
            let mut bans: HashSet<String> = bans_for(data, &bst, key);
            bans.extend(style_bans(data, &bst, key, outfit_style));
            if key == "n_act" {
                let n_pos_opts = data
                    .field("n_pos")
                    .map(|f| f.opts.clone())
                    .unwrap_or_default();
                let forced_pos =
                    forced_option_pool(&n_pos_opts, |it| it.1.as_str(), "n_pos", weights);
                if forced_pos.len() == 1 {
                    let mut tmp = st.clone();
                    state_set(&mut tmp, "n_pos", &forced_pos[0].1);
                    bans.extend(bans_for(data, &tmp, key));
                    for it in &pool {
                        let mut tmp = st.clone();
                        state_set(&mut tmp, "n_act", &it.1);
                        if bans_for(data, &tmp, "n_pos").contains(&forced_pos[0].1) {
                            bans.insert(it.1.clone());
                        }
                    }
                }
            }
            if !bans.is_empty() {
                let lost_forced: Vec<String> = pool
                    .iter()
                    .filter(|it| {
                        bans.contains(&it.1) && option_weight(weights, key, &it.1) >= WEIGHT_MAX
                    })
                    .map(|it| it.1.clone())
                    .collect();
                let kept: Vec<super::RoleOption> = pool
                    .iter()
                    .filter(|it| !bans.contains(&it.1))
                    .cloned()
                    .collect();
                if !kept.is_empty() && kept.len() != pool.len() {
                    nt.push(format!(
                        "联动：{} 剔除 {} 项矛盾的候选",
                        lab(field, key),
                        pool.len() - kept.len()
                    ));
                    if !lost_forced.is_empty() {
                        nt.push(format!(
                            "⚠️ 「{}」点名的 {} 与当前状态矛盾，本次未生效",
                            lab(field, key),
                            lost_forced.join("、")
                        ));
                    }
                    pool = kept;
                }
            }
            let forced_pool = if role_pick && is_char_appear_field(key) {
                Vec::new()
            } else {
                forced_option_pool(&pool, |it| it.1.as_str(), key, weights)
            };
            let take = if field.req
                || fw >= WEIGHT_MAX
                || !forced_pool.is_empty()
                || tuned.contains(key)
            {
                true
            } else if key == "n_canon" {
                pass_rng.random();
                ctx.scene_pick
            } else if (key == "outfit" || key == "makeup")
                && !["", "auto"].contains(&resolve_choice(data, outfit_style).as_str())
            {
                true
            } else {
                pass_rng.random()
                    < clamp_prob(eff_p * sw * fw * layer_bias(data, &st, key, outfit_style))
            };
            if !take {
                continue;
            }
            let sst = if key == "outfit" {
                anchor_st(&st)
            } else {
                st.clone()
            };
            let src = if forced_pool.is_empty() {
                &pool
            } else {
                &forced_pool
            };
            let pick = weighted_pick(&mut pass_rng, src, |it| {
                option_weight(weights, key, &it.1)
                    * sw
                    * fw
                    * bias_for(data, &st, key, &it.1)
                    * style_bias(data, &sst, key, &it.1, outfit_style)
                    * field_option_bias(data, key, outfit_style, &it.1)
            });
            let Some(pick) = pick else {
                nt.push(format!("字段「{}」候选权重全为 0，本次未抽取", field.lab));
                continue;
            };
            state_set(&mut st, key, &pick.1);
            dr.push((
                key.to_string(),
                pick.0.clone(),
                pick.1.clone(),
                pick.2,
                option_weight(weights, key, &pick.1),
            ));
            if !forced_pool.is_empty() {
                state_push_forced(&mut st, key, &pick.0, &pick.1);
            }
        }
    }

    let preset_id = state_str(&st, "n_canon");
    if !preset_id.is_empty() && canon(data).contains_key(&preset_id) {
        let mut fl: HashSet<String> = locks.iter().chain(forced.keys()).cloned().collect();
        if !["", "auto"].contains(&resolve_choice(data, outfit_style).as_str()) {
            fl.insert("outfit".to_string());
        }
        let filled = apply_preset(
            data,
            &mut st,
            &preset_id,
            lv,
            weights,
            &fl,
            Some(&mut pass_rng),
            variant_pick,
            Some(variant_seed),
        );
        if !filled.is_empty() {
            nt.push(format!("已应用法典场景：{}", filled.join("、")));
        }
    }

    let has_scene = !state_str(&st, "n_canon").is_empty();
    let scene_has_outfit = has_scene
        && state_str_list(&st, "_preset_fields")
            .iter()
            .any(|key| GARMENT_FIELDS.contains(&key.as_str()));
    state_set_bool(&mut st, "_scene_has_outfit", scene_has_outfit);
    let scene_drop_fields: HashSet<String> = data
        .scene(&state_str(&st, "n_canon"))
        .map(|s| s.drop_fields.iter().cloned().collect())
        .unwrap_or_default();
    state_set_bool(
        &mut st,
        "_scene_no_outfit",
        has_scene
            && ["outfit", "top", "bottom"]
                .iter()
                .any(|key| scene_drop_fields.contains(*key)),
    );

    let forced_tags = super::state_forced_rows(&st);
    let overrode: HashSet<String> = state_str_list(&st, "_preset_overrode_forced")
        .into_iter()
        .collect();
    let no_emit = ["n_canon", "n_extra", "nl"];
    let effective_forced: Vec<&(String, String, String)> = forced_tags
        .iter()
        .filter(|row| !overrode.contains(&row.0) && !no_emit.contains(&row.0.as_str()))
        .collect();
    if !effective_forced.is_empty() {
        nt.push(format!(
            "按选项权重 3 强制出现：{}",
            effective_forced
                .iter()
                .map(|row| row.1.clone())
                .collect::<Vec<_>>()
                .join("、")
        ));
    }
    if !overrode.is_empty() {
        nt.push(format!(
            "场景表情优先（L{} 场景）→ 权重点名的 {} 已让路",
            canon_level(data, &preset_id),
            forced_tags
                .iter()
                .filter(|row| overrode.contains(&row.0))
                .map(|row| row.1.clone())
                .collect::<Vec<_>>()
                .join("、")
        ));
    }

    let sel = expand_roles(data, ctx.selected_roles);
    let mut triggers: Vec<String> = Vec::new();
    let mut auto_role = false;
    if !role_pick {
        let fr = ctx.force_role.trim();
        if !fr.is_empty() {
            nt.push(format!(
                "已勾选「不指定角色」→ 手填的 `{fr}` 本次不生效（清空「指定角色」或取消勾选即恢复）"
            ));
        }
        if !sel.is_empty() {
            nt.push(format!(
                "已勾选「不指定角色」→ 角色库里已选的 {} 位本次不生效（取消勾选即恢复）",
                sel.len()
            ));
        }
        nt.push(
            "已勾选「不指定角色」→ 不抽角色，发色 / 瞳色 / 体型 / 发型全部按词库权重抽取"
                .to_string(),
        );
    } else if !ctx.force_role.is_empty() {
        triggers = expand_roles(data, &[ctx.force_role.to_string()]);
        if !sel.is_empty() {
            nt.push("手填角色已覆盖角色库里的选择".to_string());
        }
        if scene_says_no_role(data, &state_str(&st, "n_canon")) {
            nt.push("⚠️ 该场景声明「画框里没有脸」，但手填了角色 —— 角色名会把镜头拉回脸部，建议清空「指定角色」".to_string());
        }
    } else if !sel.is_empty() {
        triggers = sel.clone();
        if scene_says_no_role(data, &state_str(&st, "n_canon")) {
            nt.push("⚠️ 该场景声明「画框里没有脸」，但角色库里选了角色 —— 角色名会把镜头拉回脸部，建议取消选择".to_string());
        }
    } else if locks.contains("role") {
        nt.push("角色字段已锁定 → 不自动抽角色（特写搭配用这招把画框锁在局部）".to_string());
    } else if scene_says_no_role(data, &state_str(&st, "n_canon")) {
        nt.push("场景声明「画框里没有脸」→ 不自动抽角色（角色名会把镜头拉回面部）；要角色请在面板里显式选择".to_string());
    } else {
        let want = girl_count_for(&state_str(&st, "count"));
        let mut got = pick_random_roles(
            data,
            &mut pass_rng,
            lv,
            want,
            ctx.works_resolved,
            ctx.role_fav_only,
            ctx.favorites,
        );
        if got.is_empty() && ctx.role_fav_only && !ctx.works_resolved.is_empty() {
            got = pick_random_roles(data, &mut pass_rng, lv, want, &[], true, ctx.favorites);
            if !got.is_empty() {
                nt.push(format!(
                    "⚠️ 指定作品 ∩ 收藏为空 → 已退化为「只在收藏内」随机（{} 位）",
                    got.len()
                ));
            }
        }
        if got.is_empty() && ctx.role_fav_only {
            got = pick_random_roles(
                data,
                &mut pass_rng,
                lv,
                want,
                ctx.works_resolved,
                false,
                ctx.favorites,
            );
            if got.is_empty() && !ctx.works_resolved.is_empty() {
                got = pick_random_roles(data, &mut pass_rng, lv, want, &[], false, &[]);
            }
            if !got.is_empty() {
                nt.push(format!(
                    "⚠️ 收藏池在当前档位没有可用角色{} → 已回退到普通随机（{} 位）",
                    if ctx.favorites_count == 0 {
                        "（收藏 0 位）".to_string()
                    } else {
                        format!("（收藏 {} 位）", ctx.favorites_count)
                    },
                    got.len()
                ));
            }
        }
        if got.is_empty() && !ctx.works_resolved.is_empty() {
            got = pick_random_roles(data, &mut pass_rng, lv, want, &[], false, &[]);
            if !got.is_empty() {
                nt.push(format!(
                    "⚠️ 指定的作品在当前档位下没有可用角色 → 已回退全库随机（{} 位）",
                    got.len()
                ));
            }
        }
        if !got.is_empty() {
            triggers = got.clone();
            auto_role = true;
            let works_str = ctx
                .works_resolved
                .iter()
                .map(|w| format!("`{w}`"))
                .collect::<Vec<_>>()
                .join("/");
            let src = if !ctx.works_resolved.is_empty() && ctx.role_fav_only {
                format!("作品 {works_str} ∩ 收藏")
            } else if !ctx.works_resolved.is_empty() {
                format!("作品 {works_str}")
            } else if ctx.role_fav_only {
                "收藏".to_string()
            } else {
                "全库".to_string()
            };
            nt.push(format!(
                "未选角色 → 从{src}按人数组合抽了 {} 位：{}",
                got.len(),
                got.iter()
                    .map(|g| format!("`{g}`"))
                    .collect::<Vec<_>>()
                    .join("、")
            ));
        }
    }

    if !triggers.is_empty() {
        let mut duo_filled = 0;
        if ctx.duo_role_fill && !auto_role && triggers.len() < 3 {
            let mut want_g =
                girl_count_for(&state_str(&st, "count")).min(3) - triggers.len() as i64;
            while want_g > 0 {
                let (partner, mode) = pick_duo_partner(
                    data,
                    &mut pass_rng,
                    lv,
                    &triggers[0],
                    &triggers,
                    ctx.role_fav_only,
                    ctx.works_filter,
                    ctx.favorites,
                );
                if partner.is_empty() {
                    break;
                }
                triggers.push(partner.clone());
                duo_filled += 1;
                want_g -= 1;
                if mode == "same_work" {
                    nt.push(format!(
                        "双女自动补位：同作品「{}」→ 补上第二位女性 `{}`（避免模型把同一个人画两遍）",
                        role_short(&triggers[0]),
                        role_short(&partner)
                    ));
                } else if mode == "unknown_work" {
                    nt.push(format!(
                        "⚠️ 双女自动补位：角色 `{}` 不在角色库里（查不到所属作品）→ 已回退全库随机补位 `{}`",
                        role_short(&triggers[0]),
                        role_short(&partner)
                    ));
                } else {
                    nt.push(format!(
                        "⚠️ 双女自动补位：角色 `{}` 的作品里只有她一位女性 → 已回退全库随机补位 `{}`（两位可能不同世界观）",
                        role_short(&triggers[0]),
                        role_short(&partner)
                    ));
                }
            }
        }
        let count_locked =
            state_str_list(outer_state, "_preset_fields").contains(&"count".to_string());
        nt.extend(apply_selected_roles(
            data,
            &mut st,
            &triggers,
            lv,
            !auto_role && !count_locked && duo_filled == 0,
        ));
        state_set_num(&mut st, "_role_count", triggers.len() as i64);
        if !nt
            .iter()
            .any(|x| x.starts_with("已锁定服装") || x.starts_with("已启用服装"))
        {
            let mut names: Vec<String> = Vec::new();
            for trigger in triggers.iter().take(3) {
                if let Some(item) = outfit_item(data, trigger) {
                    let zh = if !item.zh.is_empty() {
                        item.zh.clone()
                    } else {
                        item.id.clone()
                    };
                    names.push(format!(
                        "{zh}（{}）",
                        trigger.split(',').next().unwrap_or("").trim()
                    ));
                }
            }
            if !names.is_empty() {
                if triggers.len() >= 2 {
                    nt.push(format!(
                        "已启用服装：{} —— 多人时按人绑定成整句（共享服装字段已清空，随机抽不到别的衣服）",
                        names.join(" / ")
                    ));
                } else {
                    nt.push(format!(
                        "已锁定服装：{} —— 本张服装字段全部闭麦，随机抽不到别的衣服",
                        names[0]
                    ));
                }
            }
        }
    }

    let sex_target = forced_sex_count_target(data, weights);
    if !sex_target.is_empty()
        && state_truthy(&st, "_sex_count_fix")
        && !state_forced_keys(&st).contains("count")
    {
        let current = state_str(&st, "count");
        if !count_satisfies(&current, &sex_target) && girl_count_for(&current) == 1 {
            state_set(&mut st, "count", &sex_target);
            nt.push(format!(
                "性行为已点名必现 → 人数由 `{current}`（按角色数改写）抬到 `{sex_target}`"
            ));
        }
    }

    let picked = resolve_library_pick(data, ctx.lib, lv, ctx.seed, &st, outfit_style);
    let lib_pick: Option<LibraryPick> = if !picked.on {
        None
    } else {
        if !picked.why.is_empty() {
            nt.push(picked.why.clone());
        }
        Some(picked)
    };
    if let Some(p) = &lib_pick {
        if let Ok(value) = serde_json::to_value(p) {
            st.insert("_lib_pick".to_string(), value);
        }
    }

    if !state_str(&st, "role").is_empty() {
        if triggers.len() >= 2 {
            let forced_keys = state_forced_keys(&st);
            let mut dynamic: Vec<String> = state_dynamic_list(&st);
            let duo_appearance = if ctx.appearance_follow {
                duo_appearance_text(data, &triggers)
            } else {
                String::new()
            };
            if !duo_appearance.is_empty() {
                state_set(&mut st, "_duo_appearance", &duo_appearance);
                add_dynamic_list(&mut dynamic, &duo_appearance);
                for key in ["hair_color", "eyes_color"] {
                    if !forced_keys.contains(key) && !state_str(&st, key).is_empty() {
                        state_set(&mut st, key, "");
                    }
                }
                state_set(&mut st, "_appearance", "duo");
                nt.push(format!(
                    "多位角色：外貌按人绑定（{}）",
                    triggers.join(" / ")
                ));
            } else {
                state_set(&mut st, "_appearance", "multi");
                nt.push("多位角色：已跳过外貌对齐（各自保留官方特征）".to_string());
            }
            let scene_has_outfit = state_truthy(&st, "_scene_has_outfit");
            let duo_nude =
                state_is_nude(&st) || scene_clothing_is_subject(data, &state_str(&st, "n_canon"));
            let duo_outfit = if duo_nude {
                String::new()
            } else {
                duo_outfit_text(
                    data,
                    ctx.lib,
                    &triggers,
                    lv,
                    scene_has_outfit,
                    lib_pick.as_ref(),
                )
            };
            if duo_nude
                && triggers
                    .iter()
                    .take(3)
                    .any(|t| outfit_item(data, t).is_some())
                && !nt.iter().any(|n| n.contains("角色服装预设让路"))
            {
                nt.push(
                    "角色服装预设让路：本轮点名裸体或场景主体就是衣物，双人也按此处理".to_string(),
                );
            }
            if !duo_outfit.is_empty() {
                state_set(&mut st, "_duo_outfit", &duo_outfit);
                add_dynamic_list(&mut dynamic, &duo_outfit);
                let mut duo_drop: HashSet<String> = [
                    "outfit",
                    "top",
                    "bottom",
                    "cloth_color",
                    "cloth_mat",
                    "cloth_state_sfw",
                ]
                .iter()
                .map(|s| s.to_string())
                .collect();
                for trigger in triggers.iter().take(3) {
                    if let Some(item) = outfit_item(data, trigger) {
                        for key in &item.drop {
                            duo_drop.insert(key.clone());
                        }
                    }
                }
                let mut sorted: Vec<String> = duo_drop.into_iter().collect();
                sorted.sort();
                for key in sorted {
                    if !forced_keys.contains(&key) && !state_str(&st, &key).is_empty() {
                        state_set(&mut st, &key, "");
                    }
                }
                if triggers
                    .iter()
                    .take(3)
                    .all(|t| outfit_item(data, t).is_some())
                {
                    let rm = strip_scene_clothing(&mut st);
                    if !rm.is_empty() {
                        state_set_bool(&mut st, "_scene_has_outfit", false);
                        if !nt.iter().any(|n| n.contains("压过场景推荐服装")) {
                            nt.push(format!(
                                "官方预设压过场景推荐服装 → 已清掉场景里的服装描述：{}{}",
                                rm.iter().take(4).cloned().collect::<Vec<_>>().join("、"),
                                if rm.len() > 4 { "…" } else { "" }
                            ));
                        }
                    }
                }
                nt.push("多位角色：服装按人绑定（各自启用中的预设）".to_string());
            } else if triggers
                .iter()
                .take(3)
                .any(|t| outfit_item(data, t).is_some())
            {
                nt.push(
                    "⚠️ 多位角色：服装预设里没有可写入的标签（或档位不足）→ 共享服装字段按随机处理"
                        .to_string(),
                );
            }
            if ctx.appearance_follow {
                let duo_feat = duo_feat_text(
                    data,
                    ctx.lib,
                    &triggers,
                    ctx.seed,
                    lv,
                    scene_has_outfit,
                    lib_pick.as_ref(),
                );
                if !duo_feat.is_empty() {
                    state_set(&mut st, "_duo_feat", &duo_feat);
                    add_dynamic_list(&mut dynamic, &duo_feat);
                    nt.push("多位角色：官方配件按人绑定".to_string());
                }
            }
            if !dynamic.is_empty() {
                state_set_list(&mut st, "_nl_dynamic", dynamic);
            }
        } else if !ctx.appearance_follow {
            state_set(&mut st, "_appearance", "off");
            nt.push("角色外貌对齐已关闭 —— 发色/瞳色按随机与权重决定".to_string());
        } else if appearance_for(data, &state_str(&st, "role")).is_empty() {
            state_set(&mut st, "_appearance", "nodata");
            nt.push("该角色没有外貌数据（不在 APPEAR 表，角色库里也没特征 tags）—— 发色瞳色交给模型自己认".to_string());
        } else {
            let changed = apply_appearance(data, &mut st, weights);
            state_set(
                &mut st,
                "_appearance",
                if changed.is_empty() {
                    "blocked"
                } else {
                    "applied"
                },
            );
            if !changed.is_empty() {
                nt.push(format!(
                    "角色外貌已对齐（会覆盖发色/瞳色等选项权重）：{}",
                    changed.join("、")
                ));
            }
        }
    }

    let hp = ctx.hair_picks;
    let explicit_hair = HAIR_STYLE_FIELDS.iter().any(|k| {
        let v = hp
            .get(*k)
            .cloned()
            .unwrap_or_else(|| HAIR_PICK_AUTO.to_string());
        let t = v.trim();
        t != HAIR_PICK_AUTO && !t.is_empty()
    });
    if !state_str(&st, "role").is_empty() {
        if triggers.len() >= 2 {
            state_set(&mut st, "_hair_style", "multi");
        } else if explicit_hair {
            let changed = apply_hair_style(data, &mut st, weights, Some(hp));
            state_set(
                &mut st,
                "_hair_style",
                if changed.is_empty() {
                    "blocked"
                } else {
                    "picked"
                },
            );
            if !changed.is_empty() {
                nt.push(format!("发型按选择器指定：{}", changed.join("、")));
            }
        } else if !ctx.hair_follow {
            state_set(&mut st, "_hair_style", "off");
            nt.push("角色发型对齐已关闭 —— 发型按随机与权重决定".to_string());
        } else if hair_style_for(data, &state_str(&st, "role")).is_empty() {
            state_set(&mut st, "_hair_style", "nodata");
            nt.push("该角色没有官方发型数据 —— 发型交给随机".to_string());
        } else {
            let changed = apply_hair_style(data, &mut st, weights, None);
            state_set(
                &mut st,
                "_hair_style",
                if changed.is_empty() {
                    "blocked"
                } else {
                    "applied"
                },
            );
            if !changed.is_empty() {
                nt.push(format!(
                    "角色发型已对齐（长度 / 束法 / 卷度）：{}",
                    changed.join("、")
                ));
            }
        }
    } else if explicit_hair {
        let changed = apply_hair_style(data, &mut st, weights, Some(hp));
        state_set(
            &mut st,
            "_hair_style",
            if changed.is_empty() {
                "blocked"
            } else {
                "picked"
            },
        );
        if !changed.is_empty() {
            nt.push(format!(
                "发型按选择器指定（本次不抽角色）：{}",
                changed.join("、")
            ));
        }
    }

    let breast = ctx.breast_size.trim();
    let breast_en = match breast {
        "平胸" => Some("flat chest"),
        "小胸" => Some("small breasts"),
        "中等" => Some("medium breasts"),
        "大胸" => Some("large breasts"),
        "巨乳" => Some("huge breasts"),
        "爆乳" => Some("gigantic breasts"),
        _ => None,
    };
    if let Some(en) = breast_en {
        state_set(&mut st, "figure", en);
        state_set(&mut st, "_breast_size", en);
        nt.push(format!("胸部大小：身材轮廓锁定为「{breast}」（{en}）"));
    } else if ctx.big_breasts {
        state_set(&mut st, "figure", "huge breasts");
        state_set_bool(&mut st, "_big_breasts", true);
        nt.push("巨乳开关：身材轮廓锁定为「巨乳」（huge breasts）（旧版开关兼容，建议改用「胸部大小」下拉）".to_string());
    }

    let ban2 = apply_bans(data, &mut st, &preset_id);
    if !ban2.is_empty() {
        nt.push(format!("禁项·参数复核后清空：{}", ban2.join("、")));
    }
    let cleared = sanitize(data, &mut st, weights);
    if !cleared.is_empty() {
        nt.push(format!("互斥消解清空：{}", cleared.join("、")));
    }
    for note in apply_count_toy_rule(data, &mut st, lv, weights) {
        nt.push(note);
    }
    for n in colorize(data, &mut st) {
        nt.push(n);
    }
    (st, dr, nt)
}

fn collect_with_feat(
    ctx: &DrawCtx,
    st: &mut StateMap,
    extra_body: &str,
    notes: &mut Vec<String>,
) -> Vec<String> {
    let data = ctx.data;
    let lv = ctx.lv;
    let mut eb = extra_body.to_string();
    let mut hint = term_hint_text(data, st);
    let scene_nl = state_str(st, "_scene_nl").trim().to_string();
    if !scene_nl.is_empty() {
        hint = if hint.is_empty() {
            scene_nl
        } else {
            format!("{hint} {scene_nl}")
        };
    }
    if !hint.is_empty() {
        eb = if eb.trim().is_empty() {
            hint
        } else {
            format!("{}, {hint}", eb.trim())
        };
    }
    for key in ["_duo_appearance", "_duo_outfit", "_duo_feat"] {
        let duo = state_str(st, key).trim().to_string();
        if !duo.is_empty() {
            eb = if eb.trim().is_empty() {
                duo
            } else {
                format!("{}, {duo}", eb.trim())
            };
        }
    }
    let mut obody = String::new();
    if state_num(st, "_role_count", 1) < 2 {
        let pick = state_lib_pick(st);
        let (mut oex, mut odrop, mut oset) = effective_outfit(
            data,
            ctx.lib,
            &state_str(st, "role"),
            lv,
            state_truthy(st, "_scene_has_outfit"),
            pick.as_ref(),
        );
        let nude_now = state_is_nude(st);
        let preset_yields = nude_now || scene_clothing_is_subject(data, &state_str(st, "n_canon"));
        if !oex.is_empty() && preset_yields {
            oex.clear();
            odrop.clear();
            oset.clear();
            if !notes.iter().any(|n| n.contains("角色服装预设让路")) {
                notes.push(format!(
                    "角色服装预设让路：本轮{}",
                    if nude_now {
                        "点名裸体（场景或档位内容包），穿与不穿不能同时成立"
                    } else {
                        "的主体就是衣物（特写 / 丝袜 / 换装中），压掉之后场景不成立"
                    }
                ));
            }
        } else if !oex.is_empty() {
            let rm = strip_scene_clothing(st);
            if !rm.is_empty() {
                state_set_bool(st, "_scene_has_outfit", false);
                if !notes.iter().any(|n| n.contains("压过场景推荐服装")) {
                    notes.push(format!(
                        "官方预设压过场景推荐服装 → 已清掉场景里的服装描述：{}{}",
                        rm.iter().take(4).cloned().collect::<Vec<_>>().join("、"),
                        if rm.len() > 4 { "…" } else { "" }
                    ));
                }
            }
        }
        if !oex.is_empty() {
            obody = oex.join(", ");
            state_set(st, "_outfit_tags", &obody);
        }
        for key in &odrop {
            state_set(st, key, "");
        }
        for (key, value) in &oset {
            state_set(st, key, value);
        }
    }
    if ctx.appearance_follow && state_num(st, "_role_count", 1) < 2 {
        let (feat_raw, drop_list, set_map) = char_feat_for(data, &state_str(st, "role"), ctx.seed);
        let mut feat = feat_raw;
        let explicit: HashSet<String> = state_str_list(st, "_hair_picks_explicit")
            .into_iter()
            .collect();
        if !feat.is_empty() && explicit.contains("hair_len") {
            feat.retain(|x| !HAIR_LEN_TAGS.contains(&x.as_str()));
        }
        if !feat.is_empty() && explicit.contains("hair_tie") {
            feat.retain(|x| !HAIR_TIE_TAGS.contains(&x.as_str()));
        }
        if !feat.is_empty() {
            let joined = feat.join(", ");
            if feat_goes_body(data, &state_str(st, "role")) {
                obody = if obody.trim().is_empty() {
                    joined.clone()
                } else {
                    format!("{}, {joined}", obody.trim())
                };
            } else {
                eb = if eb.trim().is_empty() {
                    joined.clone()
                } else {
                    format!("{}, {joined}", eb.trim())
                };
            }
            state_set(st, "_char_feat", &joined);
        }
        for key in &drop_list {
            if explicit.contains(key) {
                continue;
            }
            state_set(st, key, "");
        }
        for (key, value) in &set_map {
            state_set(st, key, value);
        }
    }
    collect(data, st, &eb, &obody)
}

pub fn level_floor_candidates(
    data: &WardrobeData,
    field_key: &str,
    lv: i64,
    state: &StateMap,
) -> Vec<(String, String)> {
    let Some((_, field)) = field_by_key(data, field_key) else {
        return Vec::new();
    };
    let count = state_str(state, "count");
    let solo = !count_has_partner(&count);
    let multi = girl_count_for(&count) >= 2;
    let bans = bans_for(data, state, field_key);
    let mut out: Vec<(String, String)> = Vec::new();
    let hand_slots = hand_slot(data);
    let holders = !hand_slot_state(data, state).is_empty();
    for (zh, en) in &field.opts {
        if bans.contains(en) {
            continue;
        }
        if tag_level(data, en) != lv {
            continue;
        }
        if option_level(data, field_key, en) > lv {
            continue;
        }
        if hand_slots
            .get(field_key)
            .map(|list| list.contains(en))
            .unwrap_or(false)
            && holders
        {
            continue;
        }
        let low = en.trim().to_lowercase();
        if MULTI_CLEAR_FIELDS.contains(&field_key) && multi {
            continue;
        }
        if solo
            && PARTNER_GATED_FIELDS.contains(&field_key)
            && !SOLO_OK_PARTNER_OPTS.contains(&low.as_str())
        {
            continue;
        }
        if GROUP_ONLY_TAGS.contains(&low.as_str()) && !count_is_group(&count) {
            continue;
        }
        if YURI_TOY_TAGS.contains(&low.as_str()) && !is_yuri_count(&count) {
            continue;
        }
        out.push((zh.clone(), en.clone()));
    }
    out
}

const MULTI_CLEAR_FIELDS: [&str; 3] = ["n_act", "n_pos", "n_cum"];

#[allow(clippy::too_many_arguments)]
pub fn ensure_level_floor(
    data: &WardrobeData,
    state: &mut StateMap,
    lv: i64,
    weights: &WardrobeWeights,
    locks: &HashSet<String>,
    preset_id: &str,
    rng: &mut WardrobeRandom,
    cap: Option<usize>,
    cap_auto: bool,
) -> Vec<String> {
    if lv <= 0 {
        return Vec::new();
    }
    let dropped: HashSet<String> = data
        .scene(preset_id)
        .map(|s| s.drop_fields.iter().cloned().collect())
        .unwrap_or_default();
    if let Some(mut pack) = pose_level_pack(
        data,
        state,
        lv,
        weights,
        locks,
        &dropped,
        preset_id,
        Some(rng),
    ) {
        if let Some(cap) = cap {
            let limit = if cap_auto {
                tag_cap_for(&state_str(state, "count"))
            } else {
                cap
            };
            let trimmed = trim_to_cap(data, state, limit, weights);
            if !trimmed.is_empty() {
                pack.push(format!("姿势包后裁到上限：{}", trimmed.join("、")));
            }
        }
        return pack;
    }
    let real = effective_level(data, state);
    if real >= lv {
        return Vec::new();
    }
    let forced_keys = state_forced_keys(state);
    let mut tried: Vec<String> = Vec::new();
    for key in LEVEL_FLOOR_ORDER {
        if locks.contains(key) || dropped.contains(key) || forced_keys.contains(key) {
            continue;
        }
        if blocked_by_weight(data, weights, key) {
            continue;
        }
        let Some((_, field)) = field_by_key(data, key) else {
            continue;
        };
        let cands = level_floor_candidates(data, key, lv, state);
        if cands.is_empty() {
            tried.push(key.to_string());
            continue;
        }
        let pick = weighted_pick(rng, &cands, |it| {
            option_weight(weights, key, &it.1).max(0.0)
        });
        let chosen = pick.unwrap_or_else(|| cands[0].clone());
        state_set(state, key, &chosen.1);
        return vec![format!(
            "高等级保底：实际 L{real} < 选 L{lv}，补 `{}` = {}（{}）",
            lab(field, key),
            chosen.0,
            chosen.1
        )];
    }
    vec![format!(
        "高等级保底：实际 L{real} < 选 L{lv}，但无可用载体（已锁 / 已闭麦：{}）—— 本张会低于所选档",
        if tried.is_empty() {
            "全部字段".to_string()
        } else {
            tried.join("、")
        }
    )]
}

#[derive(Debug, Clone, Default)]
pub struct Admission {
    pub over_level: bool,
    pub over_fields: Vec<String>,
}

pub fn check_admission(
    data: &WardrobeData,
    _tags: &[String],
    state: &StateMap,
    lv: i64,
) -> Admission {
    let mut over: Vec<String> = state
        .iter()
        .filter(|(key, _)| {
            !key.starts_with('_')
                && state_truthy(state, key)
                && field_slot(key).is_some()
                && field_value_num(data, key, &state_str(state, key)) > lv
        })
        .map(|(key, _)| key.clone())
        .collect();
    over.sort();
    Admission {
        over_level: !over.is_empty(),
        over_fields: over,
    }
}

struct Best {
    sc: [i64; 2],
    state: StateMap,
    drawn: Vec<Drawn5>,
    step_notes: Vec<String>,
    cap: usize,
}

pub fn draw(data: &WardrobeData, input: &DrawInput) -> DrawResult {
    let mut weights: WardrobeWeights = match &input.weights {
        Some(w) => parse_weights(w),
        None => empty_weights(),
    };
    let mut level_key = resolve_level(data, input.level.as_deref(), "suggestive");
    let mut lv = data
        .nsfw_tables
        .target_num
        .get(&level_key)
        .copied()
        .unwrap_or(1);
    let locks: HashSet<String> = input
        .locks
        .clone()
        .unwrap_or_default()
        .into_iter()
        .collect();
    let mut forced: BTreeMap<String, String> = input.forced.clone().unwrap_or_default();
    let mut notes: Vec<String> = Vec::new();
    let seeded = input.seed.map(|s| s >= 0).unwrap_or(false);
    let seed: Option<i64> = if seeded { input.seed } else { None };
    let role_pick = input.role_pick != Some(false);
    let scene_pick = input.scene_pick == Some(true);
    let duo_role_fill = input.duo_role_fill != Some(false);
    let dry_skin_filter = input.dry_skin_filter == Some(true);
    let dry_skin_groups = input.dry_skin_groups.clone().unwrap_or_default();
    let dry_skin_tags = input.dry_skin_tags.clone().unwrap_or_default();

    let selected_raw: Vec<String> = match &input.selected_roles {
        Some(Value::String(s)) => parse_selected_roles(s),
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
        _ => Vec::new(),
    };
    let mut selected_roles: Vec<String> =
        selected_raw.into_iter().filter(|s| !s.is_empty()).collect();
    let mut force_role = input
        .force_role
        .clone()
        .unwrap_or_default()
        .trim()
        .to_string();

    let pick_pool_mode = input
        .pick_pool_mode
        .clone()
        .unwrap_or_default()
        .trim()
        .to_string();
    let pick_pool_ids = input
        .pick_pool_ids
        .clone()
        .unwrap_or_default()
        .trim()
        .to_string();
    if !pick_pool_mode.is_empty() && !pick_pool_ids.is_empty() && !forced.contains_key("n_canon") {
        let ids: Vec<String> = pick_pool_ids
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let valid: Vec<String> = ids
            .into_iter()
            .filter(|id| data.scene(id).is_some())
            .collect();
        if !valid.is_empty() {
            let mut prng = if seeded {
                WardrobeRandom::new(seed.unwrap_or(0))
            } else {
                WardrobeRandom::unseeded()
            };
            let picked = valid[prng.randrange(valid.len() as i64, None, 1) as usize].clone();
            forced.insert("n_canon".to_string(), picked.clone());
            let scene = data.scene(&picked);
            let label = match pick_pool_mode.as_str() {
                "pose" => "姿势库",
                "art" => "艺术构图",
                "near" => "特写搭配",
                "weapon" => "武器场景",
                other => other,
            };
            notes.push(format!(
                "勾选池随机（{label} {} 条）→ 本次抽到「{}」",
                valid.len(),
                scene
                    .map(|s| s.zh.clone())
                    .unwrap_or_else(|| picked.clone())
            ));
            let need_lv = scene.map(|s| s.level).unwrap_or(0);
            if need_lv > lv {
                let old_key = level_key.clone();
                lv = need_lv;
                let k = level_key_for_num(data, lv);
                level_key = resolve_level(
                    data,
                    Some(if k.is_empty() {
                        old_key.as_str()
                    } else {
                        k.as_str()
                    }),
                    "suggestive",
                );
                notes.push(format!(
                    "勾选池：该场景要求 L{lv} → 档位已从 {} 升到 {}（只升不降）",
                    level_label(data, Some(&old_key)),
                    level_label(data, Some(&level_key))
                ));
            }
            if let Some(profile) = near_slim_profile(data, scene) {
                weights = slim_weights_for_near(data, &weights, scene);
                notes.push(format!(
                    "特写收紧取景：关 {} 段 / 清 {} 个字段 / 人数钉死「{}」",
                    profile.sections.len(),
                    profile.fields.len(),
                    scene
                        .map(|s| s.count_lock.clone())
                        .unwrap_or_else(|| "1girl, solo".to_string())
                ));
                if profile.drop_role {
                    selected_roles.clear();
                    force_role.clear();
                    let mut new_locks = locks.clone();
                    new_locks.insert("role".to_string());
                    notes.push("特写收紧取景：画框里没有脸 → 已清空角色并锁住 role".to_string());
                    // locks 在后续流程里是只读的；这里用局部变量替代
                    return draw_with_locks(
                        data,
                        input,
                        DrawPrepared {
                            weights,
                            level_key,
                            lv,
                            locks: new_locks,
                            forced,
                            notes,
                            seeded,
                            seed,
                            role_pick,
                            scene_pick,
                            duo_role_fill,
                            dry_skin_filter,
                            dry_skin_groups,
                            dry_skin_tags,
                            selected_roles,
                            force_role,
                        },
                    );
                }
            }
        } else {
            notes.push("⚠️ 勾选池里的 id 全都不在场景库（可能删过）→ 本次忽略勾选池".to_string());
        }
    }

    draw_with_locks(
        data,
        input,
        DrawPrepared {
            weights,
            level_key,
            lv,
            locks,
            forced,
            notes,
            seeded,
            seed,
            role_pick,
            scene_pick,
            duo_role_fill,
            dry_skin_filter,
            dry_skin_groups,
            dry_skin_tags,
            selected_roles,
            force_role,
        },
    )
}

struct DrawPrepared {
    weights: WardrobeWeights,
    level_key: String,
    lv: i64,
    locks: HashSet<String>,
    forced: BTreeMap<String, String>,
    notes: Vec<String>,
    seeded: bool,
    seed: Option<i64>,
    role_pick: bool,
    scene_pick: bool,
    duo_role_fill: bool,
    dry_skin_filter: bool,
    dry_skin_groups: String,
    dry_skin_tags: String,
    selected_roles: Vec<String>,
    force_role: String,
}

fn draw_with_locks(data: &WardrobeData, input: &DrawInput, prep: DrawPrepared) -> DrawResult {
    let mut weights = prep.weights;
    let mut level_key = prep.level_key;
    let mut lv = prep.lv;
    let locks = prep.locks;
    let forced = prep.forced;
    let mut notes = prep.notes;
    let seeded = prep.seeded;
    let seed = prep.seed;
    let role_pick = prep.role_pick;
    let scene_pick = prep.scene_pick;
    let duo_role_fill = prep.duo_role_fill;
    let dry_skin_filter = prep.dry_skin_filter;
    let dry_skin_groups = prep.dry_skin_groups;
    let dry_skin_tags = prep.dry_skin_tags;
    let selected_roles = prep.selected_roles;
    let force_role = prep.force_role;

    notes.extend(enforce_option_mutex(data, &mut weights));

    let need_lv = forced_pose_level(data, &weights);
    if need_lv > lv {
        let old_lv = lv;
        let old_key = level_key.clone();
        lv = need_lv;
        let k = level_key_for_num(data, lv);
        level_key = resolve_level(
            data,
            Some(if k.is_empty() {
                old_key.as_str()
            } else {
                k.as_str()
            }),
            "suggestive",
        );
        notes.push(format!(
            "档位按点名词条自动上调：L{old_lv} {} → L{lv} {}（词条档位高于所选档位，本张整体按新档抽取）",
            level_label(data, Some(&old_key)),
            level_label(data, Some(&level_key))
        ));
    }

    let forced_pose_fields = forced_pose_weight_fields(data, &weights);
    let block_auto_scene =
        !forced_pose_fields.is_empty() && !user_pinned_scene(&weights, &forced, &locks);

    let base_prob = match input.base_prob {
        Some(b) if b.is_finite() && b > 0.0 => b,
        _ => DEFAULT_BASE_PROB,
    };
    let auto_cap = match &input.tag_cap {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s == "自动" || s.trim().is_empty(),
        Some(_) => false,
    };
    let fixed_cap: usize = if auto_cap {
        0
    } else {
        match &input.tag_cap {
            Some(Value::Number(n)) => {
                n.as_f64().map(|v| v.trunc()).unwrap_or(0.0).max(0.0) as usize
            }
            Some(Value::String(s)) => s
                .trim()
                .parse::<f64>()
                .map(|v| v.trunc())
                .unwrap_or(0.0)
                .max(0.0) as usize,
            Some(Value::Bool(b)) => usize::from(*b),
            _ => 0,
        }
    };

    let enabled: HashSet<String> = match &input.enabled_sections {
        None => data.pools.sections.iter().map(|s| s.id.clone()).collect(),
        Some(list) => list.iter().cloned().collect(),
    };
    if !enabled.contains("count") {
        notes.push("①数量与身份段已关闭 —— 正文不含人数标签，请确认上游是否补齐".to_string());
    }

    let bad_weights = validate_weights(data, &weights);
    if !bad_weights.is_empty() {
        notes.extend(bad_weights.iter().take(6).cloned());
    }

    let role_fav_only = input.role_fav_only == Some(true);
    let favorites: Vec<String> = input.favorites.clone().unwrap_or_default();
    let favorites_count = favorites.len();
    let appearance_follow = input.appearance_follow != Some(false);
    let hair_follow = input.hair_follow != Some(false);
    let hair_picks: BTreeMap<String, String> = input.hair_picks.clone().unwrap_or_default();
    let outfit_style = input
        .outfit_style
        .clone()
        .unwrap_or_else(|| "随机".to_string());

    let works_filter: Vec<String> = match &input.role_works {
        Some(Value::String(s)) if !s.is_empty() => s
            .split(['|', ';', '\n', ',', '，'])
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
        _ => Vec::new(),
    };
    let works_resolved: Vec<String> = if works_filter.is_empty() {
        Vec::new()
    } else {
        let mut known: HashSet<String> = HashSet::new();
        for work in &data.characters.works {
            for key in [&work.id, &work.en, &work.zh] {
                known.insert(key.to_lowercase());
            }
        }
        works_filter
            .iter()
            .map(|raw| {
                let key = raw.trim().to_lowercase();
                let matched = data.characters.works.iter().find(|w| {
                    w.id.to_lowercase() == key
                        || w.en.to_lowercase() == key
                        || w.zh.to_lowercase() == key
                });
                match matched {
                    Some(w) => w.id.clone(),
                    None if known.contains(&key) => key,
                    None => String::new(),
                }
            })
            .filter(|s| !s.is_empty())
            .collect()
    };
    if !works_filter.is_empty() && works_resolved.is_empty() {
        notes.push(format!(
            "⚠️ 作品串没认出来：`{}`（可用作品 slug / 英文名 / 中文名）",
            works_filter.join("|")
        ));
    }

    let scene_coin_seed = if seeded {
        seed.unwrap_or(0)
    } else {
        rand_seed31()
    };
    let scene_coin =
        WardrobeRandom::new(
            derive_seed(&[&scene_coin_seed.to_string(), "scene_level", "0"]) as i64,
        )
        .random();
    let variant_seed = if seeded {
        seed.unwrap_or(0)
    } else {
        rand_seed31()
    };
    let variant_pick = if seeded {
        Some(
            WardrobeRandom::new(
                derive_seed(&[&seed.unwrap_or(0).to_string(), "variant", "0"]) as i64,
            )
            .random(),
        )
    } else {
        Some(rand_f64())
    };

    let lib = LibraryState::from_data(data);
    let pinned_place = scene_place(
        data,
        &pinned_scene_id(data, Some(&weights), Some(&forced), Some(lv)),
    );
    let max_retry = input.max_retry.unwrap_or(8);
    let extra_body = input.extra_body.clone().unwrap_or_default();

    let ctx = DrawCtx {
        data,
        weights: &weights,
        lv,
        locks: &locks,
        forced: &forced,
        enabled: &enabled,
        role_pick,
        scene_pick,
        outfit_style: &outfit_style,
        pinned_place,
        block_auto_scene,
        forced_pose_fields: &forced_pose_fields,
        scene_coin,
        seed,
        appearance_follow,
        hair_follow,
        hair_picks: &hair_picks,
        works_filter: &works_filter,
        works_resolved: &works_resolved,
        role_fav_only,
        favorites: &favorites,
        favorites_count,
        selected_roles: &selected_roles,
        force_role: &force_role,
        duo_role_fill,
        breast_size: input.breast_size.as_deref().unwrap_or(""),
        big_breasts: input.big_breasts == Some(true),
        lib: &lib,
    };

    let mut rng = WardrobeRandom::new(0);
    let mut outer_state: StateMap = StateMap::new();
    let mut best: Option<Best> = None;
    let mut density_notes: Vec<String> = Vec::new();
    let mut r_lo = 0.05f64;
    let mut r_hi = 1.8f64;
    let mut ratio = 1.0f64;

    for attempt in 0..8 {
        if attempt == 0 {
            rng = if seeded {
                WardrobeRandom::new(seed.unwrap_or(0))
            } else {
                WardrobeRandom::unseeded()
            };
        } else {
            let base = if seeded {
                seed.unwrap_or(0).to_string()
            } else {
                format!("{}", rand_f64())
            };
            rng =
                WardrobeRandom::new(derive_seed(&[&base, "density", &attempt.to_string()]) as i64);
        }
        let eff_p = clamp_prob(base_prob * ratio);
        let (mut state, drawn, step_notes) =
            one_pass(&ctx, &outer_state, &rng, eff_p, variant_pick, variant_seed);
        outer_state = state.clone();
        let cap = if auto_cap {
            tag_cap_for(&state_str(&state, "count"))
        } else {
            fixed_cap
        };
        let tags = collect_with_feat(&ctx, &mut state, &extra_body, &mut notes);
        let dynamic = state_dynamic_list(&state);
        let n = repair_tags(data, &tags, lv, &dynamic).0.len();
        if !auto_cap {
            best = Some(Best {
                sc: [0, 0],
                state,
                drawn,
                step_notes,
                cap,
            });
            break;
        }
        let (lo, hi) = tag_window(&state_str(&state, "count"));
        let score: i64 = if lo <= n && n <= hi {
            0
        } else if n < lo {
            (lo - n) as i64
        } else {
            (n - hi) as i64
        };
        let has_scene = !state_str(&state, "n_canon").is_empty();
        let sc = if lv <= 0 {
            [score, if has_scene { 0 } else { 1 }]
        } else {
            [if has_scene { 0 } else { 1 }, score]
        };
        let better = match &best {
            None => true,
            Some(b) => sc[0] < b.sc[0] || (sc[0] == b.sc[0] && sc[1] < b.sc[1]),
        };
        if better {
            best = Some(Best {
                sc,
                state: state.clone(),
                drawn,
                step_notes,
                cap,
            });
        }
        if score == 0 && (lv <= 0 || has_scene) {
            break;
        }
        let target = (lo + hi) / 2;
        if n < target {
            r_lo = ratio;
        } else {
            r_hi = ratio;
        }
        let new_ratio = py_round((r_lo + r_hi) / 2.0, 3);
        if (new_ratio - ratio).abs() < 1e-3 {
            break;
        }
        ratio = new_ratio;
        density_notes.push(format!("标签数 {n}（目标 {lo}–{hi}）→ 密度 {ratio} 再试"));
    }

    let chosen = best.expect("draw 没有产生任何候选结果");
    let mut state = chosen.state;
    let cap = chosen.cap;
    notes.extend(density_notes);
    notes.extend(chosen.step_notes);

    let dropped = trim_to_cap(data, &mut state, cap, &weights);

    let mut floor_locks: HashSet<String> = locks.iter().chain(forced.keys()).cloned().collect();
    floor_locks.extend(forced.keys().cloned());
    let preset_id_now = state_str(&state, "n_canon");
    let mut floor_rng = WardrobeRandom::new(derive_seed(&[
        &variant_seed.to_string(),
        "level_floor",
        &lv.to_string(),
    ]) as i64);
    let floor = ensure_level_floor(
        data,
        &mut state,
        lv,
        &weights,
        &floor_locks,
        &preset_id_now,
        &mut floor_rng,
        if cap > 0 { Some(cap) } else { None },
        auto_cap,
    );
    if !floor.is_empty() {
        notes.extend(floor.clone());
        let cleared_after_floor = sanitize(data, &mut state, &weights);
        if !cleared_after_floor.is_empty() {
            notes.push(format!("保底后消解：{}", cleared_after_floor.join("、")));
        }
        if let Some(nl_fix) = pose_nl_resync(&mut state) {
            notes.push(nl_fix);
        }
        if floor[0].contains("补 `") && effective_level(data, &state) < lv {
            notes.push(format!(
                "高等级保底失效：补的锚点被互斥消解清掉，本张实际 L{} < 选 L{lv}",
                effective_level(data, &state)
            ));
        }
    }

    let mut zero_protect: HashSet<String> = locks.iter().chain(forced.keys()).cloned().collect();
    if !state_str(&state, "role").is_empty() && appearance_follow {
        for key in super::characters::CHAR_APPEAR_FIELDS {
            zero_protect.insert(key.to_string());
        }
    }
    let zeroed = swept_zero_weight(&mut state, &weights, &zero_protect);
    if !zeroed.is_empty() {
        notes.push(format!("权重 0（关闭）清空：{}", zeroed.join("、")));
    }

    let mut tags = collect_with_feat(&ctx, &mut state, &extra_body, &mut notes);
    let dynamic = state_dynamic_list(&state);
    let (repaired_tags, mut fix_notes) = repair_tags(data, &tags, lv, &dynamic);
    tags = repaired_tags;
    state_set_num(
        &mut state,
        "_weights_tuned",
        weight_stats(&weights).3 as i64,
    );

    let mut report = check_admission(data, &tags, &state, lv);
    let mut tries = 0;
    while report.over_level && tries < max_retry && forced.is_empty() {
        tries += 1;
        for key in &report.over_fields {
            state.remove(key);
        }
        for key in &report.over_fields {
            let pool = eligible_options(data, key, lv);
            if pool.is_empty() {
                continue;
            }
            let pick = weighted_pick(&mut rng, &pool, |it| option_weight(&weights, key, &it.1));
            if let Some(p) = pick {
                state_set(&mut state, key, &p.1);
            }
        }
        tags = collect_with_feat(&ctx, &mut state, &extra_body, &mut notes);
        let dynamic = state_dynamic_list(&state);
        let (fixed, more_fix) = repair_tags(data, &tags, lv, &dynamic);
        tags = fixed;
        for note in more_fix {
            if !fix_notes.contains(&note) {
                fix_notes.push(note);
            }
        }
        report = check_admission(data, &tags, &state, lv);
    }
    if tries > 0 {
        notes.push(format!("超档回滚 {tries} 轮"));
    }
    if !fix_notes.is_empty() {
        notes.push(format!(
            "成品自动修复 {} 项：{}{}",
            fix_notes.len(),
            fix_notes
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join("；"),
            if fix_notes.len() > 8 { "…" } else { "" }
        ));
    }

    if state.contains_key("_nl_dynamic") {
        let mut list = state_dynamic_list(&state);
        list.sort();
        state_set_list(&mut state, "_nl_dynamic", list);
    }

    let mut out_tags = strip_role_works(&tags);
    if dry_skin_filter {
        let (kept, removed) =
            strip_skin_moisture(&out_tags, Some(&dry_skin_groups), Some(&dry_skin_tags));
        out_tags = kept;
        if !removed.is_empty() {
            let shown = removed
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join("、");
            notes.push(format!(
                "干爽过滤：剔除 {} 项（{}{}）",
                removed.len(),
                shown,
                if removed.len() > 8 { "…" } else { "" }
            ));
        }
    }
    let out_text = out_tags.join(", ");

    let drawn_items: Vec<DrawnItem> = chosen
        .drawn
        .iter()
        .map(|(field, zh, en, num, weight)| DrawnItem {
            field: field.clone(),
            zh: zh.clone(),
            en: en.clone(),
            level: *num,
            weight: py_round(*weight, 2),
        })
        .collect();
    let role_full: Vec<String> = state_str_list(&state, "_role_triggers");
    let level_label_text = level_label(data, Some(&level_key));

    DrawResult {
        text: out_text,
        state,
        level: level_key,
        level_num: lv,
        level_label: level_label_text,
        cap,
        report: DrawReport {
            over_level: report.over_level,
            over_fields: report.over_fields,
            notes: notes.clone(),
            drawn: drawn_items,
            dropped: dropped.clone(),
            seeded,
            repaired: fix_notes,
            role_full,
        },
        notes,
        dropped,
        tags: out_tags,
    }
}
