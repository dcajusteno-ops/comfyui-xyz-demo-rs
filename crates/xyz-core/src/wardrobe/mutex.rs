//! 标签互斥（`mutex.ts`）。

use std::collections::HashSet;

use super::WardrobeData;

pub fn apply_mutex(data: &WardrobeData, tags: &[String], keep: &HashSet<String>) -> Vec<String> {
    let mut result: Vec<String> = tags.to_vec();
    for group in &data.mutex_groups {
        let has_a = result.iter().any(|tag| group.a.is_match(tag));
        let has_b = result.iter().any(|tag| group.b.is_match(tag));
        if !(has_a && has_b) {
            continue;
        }
        let b_hit: Vec<&String> = result.iter().filter(|t| group.b.is_match(t)).collect();
        let a_hit: Vec<&String> = result.iter().filter(|t| group.a.is_match(t)).collect();
        let b_kept: Vec<&&String> = b_hit.iter().filter(|t| keep.contains(**t)).collect();
        let a_kept: Vec<&&String> = a_hit.iter().filter(|t| keep.contains(**t)).collect();
        if !b_kept.is_empty() && a_kept.is_empty() {
            result.retain(|tag| !(group.a.is_match(tag) && !keep.contains(tag)));
        } else if !a_kept.is_empty() && !b_kept.is_empty() {
            continue;
        } else {
            result.retain(|tag| !group.b.is_match(tag));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn mutex_drops_b_side() {
        let data = WardrobeData::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/dist/data/wardrobe"),
        )
        .unwrap();
        let tags = vec!["completely nude".to_string(), "school uniform".to_string()];
        let out = apply_mutex(&data, &tags, &HashSet::new());
        assert_eq!(out, vec!["completely nude".to_string()]);
        let keep: HashSet<String> = ["school uniform".to_string()].into_iter().collect();
        let out = apply_mutex(&data, &tags, &keep);
        assert_eq!(out, vec!["school uniform".to_string()]);
    }
}
