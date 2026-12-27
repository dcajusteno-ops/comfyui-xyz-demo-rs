//! 字体：用 `memmap2` 映射系统字体（微软雅黑 Regular/Bold、Segoe UI、Consolas），
//! 不复制到堆、不枚举系统字体（eframe `system_font_fallback: false`）。

use std::sync::{Arc, OnceLock};

use egui::{Context, FontData, FontDefinitions, FontFamily, FontId};
use memmap2::Mmap;

pub const BOLD_FAMILY: &str = "xyz-bold";

/// (字体名, 路径, ttc 索引)。微软雅黑不可再分发，运行时从系统只读映射。
const SYSTEM_FONTS: &[(&str, &str, u32)] = &[
    ("xyz-yahei", r"C:\Windows\Fonts\msyh.ttc", 0),
    ("xyz-yahei-bold", r"C:\Windows\Fonts\msyhbd.ttc", 0),
    ("xyz-segoe", r"C:\Windows\Fonts\segoeui.ttf", 0),
    ("xyz-consola", r"C:\Windows\Fonts\consola.ttf", 0),
];

static LOADED_FONTS: OnceLock<Vec<String>> = OnceLock::new();

/// 已成功加载的字体数（侧栏内存指示用）。
pub fn loaded_count() -> usize {
    LOADED_FONTS.get().map(Vec::len).unwrap_or(0)
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD_FAMILY.into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// 注册系统字体，返回实际加载成功的字体名。
pub fn install(ctx: &Context) -> Vec<String> {
    let mut fonts = FontDefinitions::default();
    let mut loaded = Vec::new();

    for (name, path, index) in SYSTEM_FONTS {
        match std::fs::File::open(path)
            .ok()
            .and_then(|file| unsafe { Mmap::map(&file) }.ok())
        {
            Some(mmap) => {
                let blob: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(mmap);
                fonts.font_data.insert(
                    (*name).to_owned(),
                    Arc::new(FontData::from_blob(blob, *index)),
                );
                loaded.push((*name).to_owned());
            }
            None => {
                let _ = path;
            }
        }
    }

    let defaults_for = |fonts: &FontDefinitions, family: FontFamily| -> Vec<String> {
        fonts.families.get(&family).cloned().unwrap_or_default()
    };
    let proportional_defaults = defaults_for(&fonts, FontFamily::Proportional);
    let monospace_defaults = defaults_for(&fonts, FontFamily::Monospace);

    let build_family = |preferred: &[&str], fallback: &[String]| -> Vec<String> {
        let mut family: Vec<String> = Vec::new();
        for name in preferred {
            if fonts.font_data.contains_key(*name) && !family.iter().any(|item| item == name) {
                family.push((*name).to_owned());
            }
        }
        for name in fallback {
            if !family.contains(name) {
                family.push(name.clone());
            }
        }
        family
    };

    let _ = LOADED_FONTS.set(loaded.clone());
    let proportional = build_family(&["xyz-yahei", "xyz-segoe"], &proportional_defaults);
    let monospace = build_family(&["xyz-consola", "xyz-yahei"], &monospace_defaults);
    let bold_family = build_family(
        &["xyz-yahei-bold", "xyz-yahei", "xyz-segoe"],
        &proportional_defaults,
    );

    fonts
        .families
        .insert(FontFamily::Proportional, proportional);
    fonts.families.insert(FontFamily::Monospace, monospace);
    fonts
        .families
        .insert(FontFamily::Name(BOLD_FAMILY.into()), bold_family);

    ctx.set_fonts(fonts);
    loaded
}
