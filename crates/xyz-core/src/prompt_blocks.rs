//! 正向提示词分块（复刻 moss-image 工作流 5 个 `StringConstantMultiline` + 两个 `JoinStringMulti` 的功能）。
//!
//! 拼接顺序与工作流接线一致：画师串 → LoRA 触发词 → 提示词 → 要求词 → 质量词，分隔符 `, `，空块跳过。
//! `positive_prompt` 仍是唯一出图依据：分块编辑后调用 `compose()` 同步回 `positive_prompt`；
//! 外部功能（转盘 / 词库 / 造型台 / 提示词编辑器等）改动 `positive_prompt` 后用 `sync_from_prompt` 合并。

use serde::{Deserialize, Serialize};

pub const PROMPT_BLOCKS_DELIMITER: &str = ", ";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PromptBlockKind {
    Prompt,
    Requirement,
    Quality,
    LoraTriggers,
    Artists,
}

impl PromptBlockKind {
    /// 界面展示顺序（与工作流截图一致：提示词、要求词、质量词、LoRA 触发词、画师串）。
    pub const UI_ORDER: [PromptBlockKind; 5] = [
        PromptBlockKind::Prompt,
        PromptBlockKind::Requirement,
        PromptBlockKind::Quality,
        PromptBlockKind::LoraTriggers,
        PromptBlockKind::Artists,
    ];

    /// 拼接顺序（工作流 JoinStringMulti 接线：画师串 → LoRA 触发词 → (提示词 + 要求词) → 质量词）。
    pub const COMPOSE_ORDER: [PromptBlockKind; 5] = [
        PromptBlockKind::Artists,
        PromptBlockKind::LoraTriggers,
        PromptBlockKind::Prompt,
        PromptBlockKind::Requirement,
        PromptBlockKind::Quality,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Prompt => "提示词",
            Self::Requirement => "要求词",
            Self::Quality => "质量词",
            Self::LoraTriggers => "LoRA 触发词",
            Self::Artists => "画师串",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Prompt => "主体与画面描述（支持 {a|b} 与 __通配符__）",
            Self::Requirement => "额外要求（姿势 / 构图 / 细节补充）",
            Self::Quality => "质量词（如 masterpiece, best quality, highres, absurdres）",
            Self::LoraTriggers => "LoRA 触发词（LoRA 管理插入触发词会写到这里）",
            Self::Artists => "画师串（画风 / 画师标签）",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptBlocks {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub requirement: String,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub lora_triggers: String,
    #[serde(default)]
    pub artists: String,
}

fn default_true() -> bool {
    true
}

impl Default for PromptBlocks {
    fn default() -> Self {
        Self {
            enabled: true,
            prompt: String::new(),
            requirement: String::new(),
            quality: String::new(),
            lora_triggers: String::new(),
            artists: String::new(),
        }
    }
}

impl PromptBlocks {
    /// 由现有正向提示词初始化：整段放进「提示词」块。
    pub fn from_prompt(text: &str) -> Self {
        Self {
            prompt: text.trim().to_owned(),
            ..Self::default()
        }
    }

    pub fn get(&self, kind: PromptBlockKind) -> &str {
        match kind {
            PromptBlockKind::Prompt => &self.prompt,
            PromptBlockKind::Requirement => &self.requirement,
            PromptBlockKind::Quality => &self.quality,
            PromptBlockKind::LoraTriggers => &self.lora_triggers,
            PromptBlockKind::Artists => &self.artists,
        }
    }

    pub fn get_mut(&mut self, kind: PromptBlockKind) -> &mut String {
        match kind {
            PromptBlockKind::Prompt => &mut self.prompt,
            PromptBlockKind::Requirement => &mut self.requirement,
            PromptBlockKind::Quality => &mut self.quality,
            PromptBlockKind::LoraTriggers => &mut self.lora_triggers,
            PromptBlockKind::Artists => &mut self.artists,
        }
    }

    /// 按工作流顺序以 `, ` 拼接非空块。
    pub fn compose(&self) -> String {
        PromptBlockKind::COMPOSE_ORDER
            .iter()
            .map(|kind| self.get(*kind).trim())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(PROMPT_BLOCKS_DELIMITER)
    }

    /// 分块内容与当前正向提示词是否不一致（外部功能改动过 `positive_prompt`）。
    pub fn is_stale(&self, positive_prompt: &str) -> bool {
        self.enabled && positive_prompt.trim() != self.compose()
    }

    /// 把外部写入的整段正向提示词同步进分块，尽量保留块结构：
    /// - 若外部是在当前拼接结果后追加（转盘 / 词库追加），把追加部分并入拼接顺序里最后一个非空块，
    ///   使 `compose()` 与外部文本完全一致；
    /// - 否则把整段写进「提示词」块并清空其余四块。
    pub fn sync_from_prompt(&mut self, positive_prompt: &str) {
        let positive = positive_prompt.trim();
        let composed = self.compose();
        if let Some(rest) = positive.strip_prefix(&composed) {
            let extra = rest
                .trim_start_matches(|c: char| c == ',' || c.is_whitespace())
                .trim();
            if extra.is_empty() {
                return;
            }
            let target = PromptBlockKind::COMPOSE_ORDER
                .iter()
                .rev()
                .copied()
                .find(|kind| !self.get(*kind).trim().is_empty())
                .unwrap_or(PromptBlockKind::Prompt);
            let slot = self.get_mut(target);
            let trimmed = slot.trim().to_owned();
            *slot = if trimmed.is_empty() {
                extra.to_owned()
            } else {
                format!("{trimmed}{PROMPT_BLOCKS_DELIMITER}{extra}")
            };
            return;
        }
        self.replace_with(positive);
    }

    /// 整段替换：全部写入「提示词」块并清空其余块（`compose() == text.trim()`）。
    pub fn replace_with(&mut self, text: &str) {
        self.prompt = text.trim().to_owned();
        self.requirement.clear();
        self.quality.clear();
        self.lora_triggers.clear();
        self.artists.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_follows_workflow_order_and_skips_empty_blocks() {
        let blocks = PromptBlocks {
            prompt: "silver hair, blue eyes".to_owned(),
            requirement: "standing, night".to_owned(),
            quality: "masterpiece, best quality".to_owned(),
            lora_triggers: "firefly_(afterflare)_(honkai:_star_rail)".to_owned(),
            artists: "wlop".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            blocks.compose(),
            "wlop, firefly_(afterflare)_(honkai:_star_rail), silver hair, blue eyes, standing, night, masterpiece, best quality"
        );
        let only_prompt = PromptBlocks::from_prompt("1girl, solo");
        assert_eq!(only_prompt.compose(), "1girl, solo");
        let empty = PromptBlocks::default();
        assert_eq!(empty.compose(), "");
        let spaced = PromptBlocks {
            quality: "  highres  ".to_owned(),
            prompt: "  ".to_owned(),
            ..Default::default()
        };
        assert_eq!(spaced.compose(), "highres");
    }

    #[test]
    fn json_roundtrip_uses_camel_case_and_defaults() {
        let blocks = PromptBlocks {
            lora_triggers: "trigger".to_owned(),
            ..PromptBlocks::default()
        };
        let value = serde_json::to_value(&blocks).unwrap();
        assert_eq!(value["loraTriggers"], "trigger");
        assert_eq!(value["enabled"], true);
        let parsed: PromptBlocks =
            serde_json::from_value(serde_json::json!({"prompt": "1girl"})).unwrap();
        assert!(parsed.enabled);
        assert_eq!(parsed.prompt, "1girl");
        assert!(parsed.requirement.is_empty());
    }

    #[test]
    fn stale_detection_ignores_surrounding_whitespace() {
        let blocks = PromptBlocks::from_prompt("1girl, solo");
        assert!(!blocks.is_stale("1girl, solo"));
        assert!(!blocks.is_stale("  1girl, solo  "));
        assert!(blocks.is_stale("1girl, solo, smile"));
        let mut disabled = blocks.clone();
        disabled.enabled = false;
        assert!(!disabled.is_stale("anything"));
    }

    #[test]
    fn sync_from_prompt_appends_into_last_non_empty_block() {
        let mut blocks = PromptBlocks {
            prompt: "1girl".to_owned(),
            quality: "masterpiece".to_owned(),
            ..Default::default()
        };
        assert_eq!(blocks.compose(), "1girl, masterpiece");
        blocks.sync_from_prompt("1girl, masterpiece, sunset");
        assert_eq!(blocks.quality, "masterpiece, sunset");
        assert_eq!(blocks.compose(), "1girl, masterpiece, sunset");
        assert!(!blocks.is_stale("1girl, masterpiece, sunset"));
    }

    #[test]
    fn sync_from_prompt_handles_empty_blocks_and_rebuild() {
        let mut blocks = PromptBlocks::default();
        blocks.sync_from_prompt("1girl, solo");
        assert_eq!(blocks.prompt, "1girl, solo");
        assert_eq!(blocks.compose(), "1girl, solo");
        // 完全不同的外部文本 → 重建到「提示词」块并清空其余块
        blocks.quality = "masterpiece".to_owned();
        blocks.artists = "wlop".to_owned();
        blocks.sync_from_prompt("a, b");
        assert_eq!(blocks.prompt, "a, b");
        assert!(blocks.quality.is_empty());
        assert!(blocks.artists.is_empty());
        assert_eq!(blocks.compose(), "a, b");
    }

    #[test]
    fn replace_with_writes_prompt_and_clears_others() {
        let mut blocks = PromptBlocks {
            prompt: "old".to_owned(),
            requirement: "req".to_owned(),
            lora_triggers: "trig".to_owned(),
            ..Default::default()
        };
        blocks.replace_with("  new prompt  ");
        assert_eq!(blocks.prompt, "new prompt");
        assert!(blocks.requirement.is_empty());
        assert!(blocks.lora_triggers.is_empty());
        assert_eq!(blocks.compose(), "new prompt");
    }
}
