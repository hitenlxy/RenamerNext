//! egui ships no Chinese glyphs: borrow them from the fonts Windows installs.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

/// In order of preference; missing files are skipped.
const SYSTEM_FONTS: &[&str] = &[
    "msjh.ttc",     // Traditional Chinese
    "msyh.ttc",     // Simplified Chinese
    "YuGothR.ttc",  // Japanese
    "malgun.ttf",   // Korean
    "seguisym.ttf", // Symbols
];

pub(crate) fn install(ctx: &egui::Context) {
    let folder = std::env::var_os("SystemRoot")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("Fonts");
    let mut fonts = FontDefinitions::default();
    for file in SYSTEM_FONTS {
        let Ok(bytes) = std::fs::read(folder.join(file)) else {
            continue;
        };
        let name = file.to_string();
        fonts
            .font_data
            .insert(name.clone(), Arc::new(FontData::from_owned(bytes)));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.clone());
        }
    }
    ctx.set_fonts(fonts);
}
