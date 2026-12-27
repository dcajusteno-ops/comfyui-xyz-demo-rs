//! 输出槽位（`slots.ts`）。

pub const SLOTS: [&str; 11] = [
    "count",
    "character",
    "appearance",
    "clothing",
    "pose",
    "expression",
    "camera",
    "scene",
    "lighting",
    "detail",
    "free",
];

pub fn field_slot(key: &str) -> Option<&'static str> {
    Some(match key {
        "count" => "count",
        "role" => "character",
        "hair_len" | "hair_color" | "hair_curl" | "hair_tie" | "hair_bangs" | "hair_fx"
        | "hair_acc" | "face_shape" | "eyes_color" | "temperament" | "figure" | "skin" | "leg" => {
            "appearance"
        }
        "emotion" | "eye_gaze" | "mouth" => "expression",
        "skin_detail" | "makeup" | "nails" | "texture_fx" | "n_theme" => "detail",
        "outfit" | "cloth_mat" | "cloth_state_sfw" | "socks" | "shoes" | "accessory"
        | "cloth_color" | "sock_color" | "top" | "bottom" | "n_state" | "n_exposure" | "n_body"
        | "n_fabric" | "n_shoes_keep" => "clothing",
        "pose_base" | "arms_hands" | "action" | "pose_risque" | "n_act" | "n_pos" | "n_orgasm"
        | "n_cum" | "n_fluid" => "pose",
        "shot_size" | "viewpoint" | "dof" | "device" | "comp" => "camera",
        "place" | "prop" | "weather" => "scene",
        "light_fx" => "lighting",
        "n_canon" | "n_extra" | "nl" => "free",
        _ => return None,
    })
}

pub fn is_no_emit_field(key: &str) -> bool {
    key == "n_canon"
}

pub const DROP_ORDER: [&str; 8] = [
    "texture_fx",
    "comp",
    "prop",
    "weather",
    "hair_acc",
    "nails",
    "skin_detail",
    "leg",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_table_covers_all_fields() {
        assert_eq!(field_slot("count"), Some("count"));
        assert_eq!(field_slot("role"), Some("character"));
        assert_eq!(field_slot("n_theme"), Some("detail"));
        assert_eq!(field_slot("n_canon"), Some("free"));
        assert_eq!(field_slot("unknown_field"), None);
        assert!(is_no_emit_field("n_canon"));
        assert!(!is_no_emit_field("nl"));
        assert_eq!(DROP_ORDER.len(), 8);
    }
}
