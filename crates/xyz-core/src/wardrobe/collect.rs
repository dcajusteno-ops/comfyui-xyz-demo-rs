//! 槽位收集（`collect.ts`）：state → 有序去重标签列表。

use std::collections::HashSet;

use super::characters::role_output_tags;
use super::mutex::apply_mutex;
use super::slots::{field_slot, is_no_emit_field, SLOTS};
use super::{state_forced_rows, state_str, state_str_list, StateMap, WardrobeData};

pub fn collect(
    data: &WardrobeData,
    state: &StateMap,
    tail_extra: &str,
    body_extra: &str,
) -> Vec<String> {
    let mut buckets: Vec<Vec<String>> = vec![Vec::new(); SLOTS.len()];
    let role_out = role_output_tags(data, state);
    for (key, _) in state.iter() {
        if key.starts_with('_') || is_no_emit_field(key) {
            continue;
        }
        let text = state_str(state, key).trim().to_string();
        if text.is_empty() {
            continue;
        }
        let Some(slot) = field_slot(key) else {
            continue;
        };
        let idx = SLOTS.iter().position(|s| *s == slot).unwrap_or(0);
        if key == "role" {
            buckets[idx].push(if !role_out.is_empty() {
                role_out.join(", ")
            } else {
                text
            });
            continue;
        }
        buckets[idx].push(text);
    }
    let mut ordered: Vec<String> = Vec::new();
    for bucket in buckets {
        ordered.extend(bucket);
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut flat: Vec<String> = Vec::new();
    for chunk in &ordered {
        for raw in chunk.split(',') {
            let tag = raw.trim().to_lowercase();
            if tag.is_empty() || seen.contains(&tag) {
                continue;
            }
            seen.insert(tag.clone());
            flat.push(tag);
        }
    }
    let mut keep: HashSet<String> = HashSet::new();
    for chunk in &role_out {
        for raw in chunk.split(',') {
            let tag = raw.trim().to_lowercase();
            if !tag.is_empty() {
                keep.insert(tag);
            }
        }
    }
    for key in state_str_list(state, "_preset_fields") {
        for raw in state_str(state, &key).split(',') {
            let tag = raw.trim().to_lowercase();
            if !tag.is_empty() {
                keep.insert(tag);
            }
        }
    }
    for (_, _, en) in state_forced_rows(state) {
        let tag = en.trim().to_lowercase();
        if !tag.is_empty() {
            keep.insert(tag);
        }
    }
    flat = apply_mutex(data, &flat, &keep);
    let body = body_extra.trim();
    if !body.is_empty() {
        for raw in body.split(',') {
            let tag = raw.trim().to_lowercase();
            if !tag.is_empty() && !seen.contains(&tag) {
                seen.insert(tag.clone());
                flat.push(tag);
            }
        }
    }
    let tail = tail_extra.trim();
    if !tail.is_empty() {
        for raw in tail.split(',') {
            let tag = raw.trim().to_lowercase();
            if !tag.is_empty() && !seen.contains(&tag) {
                seen.insert(tag.clone());
                flat.push(tag);
            }
        }
    }
    flat
}
