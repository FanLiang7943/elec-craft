//! Fonts loaded from the operating system at run time (fonts are not
//! redistributed with the application).

use std::path::{Path, PathBuf};

/// Fonts covering Chinese (and Latin) text.
const CJK_CANDIDATES: &[&str] = &[
    r"C:\Windows\Fonts\msyh.ttc",
    r"C:\Windows\Fonts\msyh.ttf",
    r"C:\Windows\Fonts\simhei.ttf",
    r"C:\Windows\Fonts\simsun.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
    "/usr/share/fonts/wqy-microhei/wqy-microhei.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    "/System/Library/Fonts/PingFang.ttc",
];

/// Latin-only fonts, used for PDF output when no CJK font is installed.
const LATIN_CANDIDATES: &[&str] = &[
    r"C:\Windows\Fonts\arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
];

fn custom() -> Option<PathBuf> {
    std::env::var_os("EC_CJK_FONT")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
}

fn first(candidates: &[&str]) -> Option<PathBuf> {
    candidates
        .iter()
        .map(Path::new)
        .find(|p| p.is_file())
        .map(Path::to_path_buf)
}

/// `$EC_CJK_FONT` or the first installed CJK font.
pub fn cjk_font_path() -> Option<PathBuf> {
    custom().or_else(|| first(CJK_CANDIDATES))
}

/// The font for PDF output: a CJK font if available, otherwise a Latin font.
pub fn pdf_font_path() -> Option<PathBuf> {
    cjk_font_path().or_else(|| first(LATIN_CANDIDATES))
}
