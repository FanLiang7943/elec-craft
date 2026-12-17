//! CJK fallback font, loaded from the operating system at run time (fonts are
//! not redistributed with the application).

use eframe::egui::{
    Context, FontData, FontFamily,
    epaint::text::{FontInsert, InsertFontFamily},
};

/// Adds the first available CJK font (or `$EC_CJK_FONT`) as a fallback for
/// all text. Returns the path used.
pub fn install_cjk_fallback(ctx: &Context) -> Option<String> {
    let path = ec_report::font::cjk_font_path()?;
    let bytes = std::fs::read(&path).ok()?;
    ctx.add_font(FontInsert::new(
        "cjk-fallback",
        FontData::from_owned(bytes),
        vec![
            InsertFontFamily {
                family: FontFamily::Proportional,
                priority: eframe::egui::epaint::text::FontPriority::Lowest,
            },
            InsertFontFamily {
                family: FontFamily::Monospace,
                priority: eframe::egui::epaint::text::FontPriority::Lowest,
            },
        ],
    ));
    Some(path.display().to_string())
}
