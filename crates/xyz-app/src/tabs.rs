//! 16 个页签与侧栏分组（对齐 `constants/index.ts`：`generationTabs` / `toolTabs` / `slotsTab` / `navGroups`；新增 `Moss 生图`）。

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TabId {
    Default,
    Multi,
    Highres,
    Anima,
    Moss,
    Wd14,
    Text,
    Xyz,
    Slots,
    Loras,
    AnimaLibrary,
    Wardrobe,
    Workbench,
    Noobai,
    Dataset,
    Notes,
}

/// 数字键 1–8 的顺序：`generationTabs + slotsTab + toolTabs`（三视图已按用户要求移除）。
pub const DIGIT_TABS: [TabId; 8] = [
    TabId::Default,
    TabId::Multi,
    TabId::Highres,
    TabId::Anima,
    TabId::Wd14,
    TabId::Text,
    TabId::Xyz,
    TabId::Slots,
];

pub const ALL_TABS: [TabId; 16] = [
    TabId::Default,
    TabId::Multi,
    TabId::Highres,
    TabId::Anima,
    TabId::Moss,
    TabId::Wd14,
    TabId::Text,
    TabId::Xyz,
    TabId::Slots,
    TabId::Loras,
    TabId::AnimaLibrary,
    TabId::Wardrobe,
    TabId::Workbench,
    TabId::Noobai,
    TabId::Dataset,
    TabId::Notes,
];

impl TabId {
    pub fn id(self) -> &'static str {
        match self {
            TabId::Default => "default",
            TabId::Multi => "multi",
            TabId::Highres => "highres",
            TabId::Anima => "anima",
            TabId::Moss => "moss",
            TabId::Wd14 => "wd14",
            TabId::Text => "text",
            TabId::Xyz => "xyz",
            TabId::Slots => "slots",
            TabId::Loras => "loras",
            TabId::AnimaLibrary => "anima-library",
            TabId::Wardrobe => "wardrobe",
            TabId::Workbench => "workbench",
            TabId::Noobai => "noobai",
            TabId::Dataset => "dataset",
            TabId::Notes => "notes",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TabId::Default => "默认生图",
            TabId::Multi => "多人工作流",
            TabId::Highres => "高清修复",
            TabId::Anima => "Anima 生图",
            TabId::Moss => "Moss 生图",
            TabId::Wd14 => "WD1.4",
            TabId::Text => "文字特效",
            TabId::Xyz => "XYZ 控制器",
            TabId::Slots => "幸运大转盘",
            TabId::Loras => "LoRA 管理",
            TabId::AnimaLibrary => "Anima 词库",
            TabId::Wardrobe => "Anima 造型台",
            TabId::Workbench => "Anima 工作台",
            TabId::Noobai => "NoobAI 抽取",
            TabId::Dataset => "数据集工作台",
            TabId::Notes => "记事本",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            TabId::Default => "Wand2",
            TabId::Multi => "UserRound",
            TabId::Highres => "ImageUp",
            TabId::Anima => "Sparkles",
            TabId::Moss => "Zap",
            TabId::Wd14 => "ScanSearch",
            TabId::Text => "Type",
            TabId::Xyz => "SlidersHorizontal",
            TabId::Slots => "Disc3",
            TabId::Loras => "Boxes",
            TabId::AnimaLibrary => "LibraryBig",
            TabId::Wardrobe => "Shirt",
            TabId::Workbench => "Blocks",
            TabId::Noobai => "Tags",
            TabId::Dataset => "Images",
            TabId::Notes => "FileText",
        }
    }

    pub fn from_id(value: &str) -> Option<TabId> {
        ALL_TABS.into_iter().find(|tab| tab.id() == value)
    }

    /// 全宽页（隐藏右侧输出面板）：`loras` / `anima-library` / `wardrobe` / `workbench` / `dataset`。
    pub fn is_full_width(self) -> bool {
        matches!(
            self,
            TabId::Loras
                | TabId::AnimaLibrary
                | TabId::Wardrobe
                | TabId::Workbench
                | TabId::Dataset
        )
    }
}

pub struct NavGroup {
    pub id: &'static str,
    pub label: &'static str,
    pub accent: bool,
    pub tabs: &'static [TabId],
}

pub const NAV_GROUPS: &[NavGroup] = &[
    NavGroup {
        id: "generate",
        label: "生成",
        accent: false,
        tabs: &[
            TabId::Default,
            TabId::Multi,
            TabId::Highres,
            TabId::Anima,
            TabId::Moss,
            TabId::Dataset,
        ],
    },
    NavGroup {
        id: "anima",
        label: "Anima 工坊",
        accent: true,
        tabs: &[
            TabId::AnimaLibrary,
            TabId::Wardrobe,
            TabId::Workbench,
            TabId::Noobai,
        ],
    },
    NavGroup {
        id: "tools",
        label: "工具",
        accent: false,
        tabs: &[
            TabId::Wd14,
            TabId::Text,
            TabId::Xyz,
            TabId::Slots,
            TabId::Loras,
            TabId::Notes,
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tabs_roundtrip_and_unique() {
        let mut ids: Vec<&str> = ALL_TABS.iter().map(|t| t.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 16);
        for tab in ALL_TABS {
            assert_eq!(TabId::from_id(tab.id()), Some(tab));
            assert!(!tab.label().is_empty());
            assert!(!tab.icon().is_empty());
        }
        assert_eq!(TabId::from_id("nope"), None);
    }

    #[test]
    fn nav_groups_cover_every_tab_once() {
        let mut seen: Vec<TabId> = Vec::new();
        for group in NAV_GROUPS {
            for tab in group.tabs {
                assert!(!seen.contains(tab), "duplicate tab {:?}", tab);
                seen.push(*tab);
            }
        }
        assert_eq!(seen.len(), 16);
        for tab in ALL_TABS {
            assert!(seen.contains(&tab), "missing tab {:?}", tab);
        }
    }

    #[test]
    fn digit_order_matches_source() {
        assert_eq!(DIGIT_TABS[0], TabId::Default);
        assert_eq!(DIGIT_TABS[4], TabId::Wd14);
        assert_eq!(DIGIT_TABS[7], TabId::Slots);
        assert!(!ALL_TABS.iter().any(|tab| tab.id() == "sheet"));
    }
}
