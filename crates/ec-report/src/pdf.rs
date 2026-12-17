//! PDF output: A4 landscape pages with a repeated table header.
//!
//! The page layout is computed first (in millimetres, independent of the PDF
//! library) and then painted with krilla. Text is measured with the font that
//! is embedded, so truncation matches the output.

use std::sync::Arc;

use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::text::{Font, TextDirection};

use ec_i18n::Localizer;

use crate::error::ReportError;
use crate::report::{Align, Report};

pub const PAGE_WIDTH_MM: f32 = 297.0;
pub const PAGE_HEIGHT_MM: f32 = 210.0;
const MARGIN: f32 = 10.0;
const TITLE_SIZE: f32 = 14.0;
const SUBTITLE_SIZE: f32 = 9.0;
const HEADING_SIZE: f32 = 11.0;
const CELL_SIZE: f32 = 8.0;
const HEADER_ROW_HEIGHT: f32 = 7.0;
const ROW_HEIGHT: f32 = 6.0;
const TABLE_TOP: f32 = MARGIN + 21.0;
const TABLE_BOTTOM: f32 = PAGE_HEIGHT_MM - MARGIN - 5.0;
const PADDING: f32 = 1.5;
const PT_PER_MM: f32 = 72.0 / 25.4;
const ELLIPSIS: &str = "…";

/// A font for PDF output (TrueType/OpenType, or one face of a collection).
#[derive(Clone)]
pub struct PdfFont {
    pub(crate) data: Arc<Vec<u8>>,
    pub(crate) index: u32,
    pub(crate) font: Font,
}

impl PdfFont {
    pub fn new(data: Vec<u8>, index: u32) -> Result<Self, ReportError> {
        let data = Arc::new(data);
        ttf_parser::Face::parse(&data, index).map_err(|_| ReportError::InvalidFont)?;
        let font = Font::new(data.clone().into(), index).ok_or(ReportError::InvalidFont)?;
        Ok(Self { data, index, font })
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Item {
    /// Text with its baseline starting at (`x`, `y`); `size` in points.
    Text {
        x: f32,
        y: f32,
        size: f32,
        text: String,
    },
    /// A filled grey rectangle.
    Shade {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
}

#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct Page {
    pub items: Vec<Item>,
}

/// Measures the width in millimetres of `text` at `size` points.
pub(crate) type Measure<'a> = dyn Fn(&str, f32) -> f32 + 'a;

/// Shortens `text` with an ellipsis so that it fits into `width` millimetres.
fn fit(text: &str, size: f32, width: f32, measure: &Measure<'_>) -> String {
    if measure(text, size) <= width {
        return text.to_owned();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate = format!("{}{ELLIPSIS}", chars.iter().collect::<String>());
        if measure(&candidate, size) <= width {
            return candidate;
        }
    }
    String::new()
}

fn cell_text(
    page: &mut Page,
    text: &str,
    (left, width): (f32, f32),
    baseline: f32,
    align: Align,
    measure: &Measure<'_>,
) {
    let inner = width - 2.0 * PADDING;
    let text = fit(text, CELL_SIZE, inner, measure);
    if text.is_empty() {
        return;
    }
    let w = measure(&text, CELL_SIZE);
    let x = match align {
        Align::Left => left + PADDING,
        Align::Center => left + (width - w) / 2.0,
        Align::Right => left + width - PADDING - w,
    };
    page.items.push(Item::Text {
        x,
        y: baseline,
        size: CELL_SIZE,
        text,
    });
}

/// Baseline of 8 pt text vertically centred in a row starting at `top`.
fn baseline(top: f32, height: f32) -> f32 {
    top + height / 2.0 + 1.0
}

/// Number of body rows that fit on one page.
pub(crate) fn rows_per_page() -> usize {
    ((TABLE_BOTTOM - TABLE_TOP - HEADER_ROW_HEIGHT) / ROW_HEIGHT).floor() as usize
}

pub(crate) fn layout(report: &Report, l: &Localizer, measure: &Measure<'_>) -> Vec<Page> {
    let title = report.title(l);
    let subtitle = report.subtitle(l);
    let headers = report.headers(l);
    let total: f32 = report.columns.iter().map(|c| c.width_mm).sum();
    let scale = (PAGE_WIDTH_MM - 2.0 * MARGIN) / total.max(1.0);
    let mut bounds = Vec::new();
    let mut x = MARGIN;
    for c in &report.columns {
        let w = c.width_mm * scale;
        bounds.push((x, w));
        x += w;
    }
    let right = x;
    let per_page = rows_per_page();

    let mut pages = Vec::new();
    for section in report.output_sections() {
        let heading = section.heading.as_ref().map(|h| h.display(l));
        let chunks: Vec<&[Vec<_>]> = if section.rows.is_empty() {
            vec![&[]]
        } else {
            section.rows.chunks(per_page).collect()
        };
        for chunk in chunks {
            let mut page = Page::default();
            let text = |page: &mut Page, x: f32, y: f32, size: f32, text: &str| {
                page.items.push(Item::Text {
                    x,
                    y,
                    size,
                    text: fit(text, size, PAGE_WIDTH_MM - MARGIN - x, measure),
                });
            };
            text(&mut page, MARGIN, MARGIN + 5.0, TITLE_SIZE, &title);
            text(&mut page, MARGIN, MARGIN + 10.0, SUBTITLE_SIZE, &subtitle);
            if let Some(heading) = &heading {
                text(&mut page, MARGIN, MARGIN + 17.0, HEADING_SIZE, heading);
            }

            page.items.push(Item::Shade {
                x: MARGIN,
                y: TABLE_TOP,
                w: right - MARGIN,
                h: HEADER_ROW_HEIGHT,
            });
            let header_baseline = baseline(TABLE_TOP, HEADER_ROW_HEIGHT);
            for ((column, header), b) in report.columns.iter().zip(&headers).zip(&bounds) {
                cell_text(
                    &mut page,
                    header,
                    *b,
                    header_baseline,
                    column.align,
                    measure,
                );
            }
            let body_top = TABLE_TOP + HEADER_ROW_HEIGHT;
            for (r, row) in chunk.iter().enumerate() {
                let top = body_top + r as f32 * ROW_HEIGHT;
                for ((column, cell), b) in report.columns.iter().zip(row).zip(&bounds) {
                    let value = cell.display(l);
                    cell_text(
                        &mut page,
                        &value,
                        *b,
                        baseline(top, ROW_HEIGHT),
                        column.align,
                        measure,
                    );
                }
            }

            let bottom = body_top + chunk.len() as f32 * ROW_HEIGHT;
            let mut y = TABLE_TOP;
            while y <= bottom + 0.01 {
                page.items.push(Item::Line {
                    x1: MARGIN,
                    y1: y,
                    x2: right,
                    y2: y,
                });
                y += if y == TABLE_TOP {
                    HEADER_ROW_HEIGHT
                } else {
                    ROW_HEIGHT
                };
            }
            for x in bounds.iter().map(|b| b.0).chain([right]) {
                page.items.push(Item::Line {
                    x1: x,
                    y1: TABLE_TOP,
                    x2: x,
                    y2: bottom,
                });
            }
            pages.push(page);
        }
    }

    let count = pages.len();
    for (i, page) in pages.iter_mut().enumerate() {
        let footer = l.tr(
            "report-page",
            &[("page", (i + 1).into()), ("pages", count.into())],
        );
        let w = measure(&footer, CELL_SIZE);
        page.items.push(Item::Text {
            x: PAGE_WIDTH_MM - MARGIN - w,
            y: PAGE_HEIGHT_MM - MARGIN,
            size: CELL_SIZE,
            text: footer,
        });
    }
    pages
}

pub(crate) fn measure_with<'a>(face: &'a ttf_parser::Face<'a>) -> impl Fn(&str, f32) -> f32 + 'a {
    let per_em = f32::from(face.units_per_em());
    let fallback = face.glyph_hor_advance(ttf_parser::GlyphId(0)).unwrap_or(0);
    move |text: &str, size: f32| {
        let units: u32 = text
            .chars()
            .map(|c| {
                face.glyph_index(c)
                    .and_then(|g| face.glyph_hor_advance(g))
                    .unwrap_or(fallback) as u32
            })
            .sum();
        units as f32 / per_em * size / PT_PER_MM
    }
}

pub fn to_pdf(report: &Report, l: &Localizer, font: &PdfFont) -> Result<Vec<u8>, ReportError> {
    let face =
        ttf_parser::Face::parse(&font.data, font.index).map_err(|_| ReportError::InvalidFont)?;
    let measure = measure_with(&face);
    let pages = layout(report, l, &measure);

    let mut document = Document::new();
    document.set_metadata(Metadata::new().title(report.title(l)));
    let settings = PageSettings::from_wh(PAGE_WIDTH_MM * PT_PER_MM, PAGE_HEIGHT_MM * PT_PER_MM)
        .ok_or_else(|| ReportError::Pdf("page size".into()))?;
    let black = Fill::default();
    let grey = Fill {
        paint: rgb::Color::new(217, 217, 217).into(),
        opacity: NormalizedF32::ONE,
        rule: Default::default(),
    };
    let stroke = Stroke {
        width: 0.5,
        ..Default::default()
    };
    for p in &pages {
        let mut page = document.start_page_with(settings.clone());
        let mut surface = page.surface();
        for item in &p.items {
            match item {
                Item::Text { x, y, size, text } => {
                    surface.set_fill(Some(black.clone()));
                    surface.set_stroke(None);
                    surface.draw_text(
                        Point::from_xy(x * PT_PER_MM, y * PT_PER_MM),
                        font.font.clone(),
                        *size,
                        text,
                        false,
                        TextDirection::Auto,
                    );
                }
                Item::Shade { x, y, w, h } => {
                    let Some(rect) =
                        Rect::from_xywh(x * PT_PER_MM, y * PT_PER_MM, w * PT_PER_MM, h * PT_PER_MM)
                    else {
                        continue;
                    };
                    let mut pb = PathBuilder::new();
                    pb.push_rect(rect);
                    if let Some(path) = pb.finish() {
                        surface.set_fill(Some(grey.clone()));
                        surface.set_stroke(None);
                        surface.draw_path(&path);
                    }
                }
                Item::Line { x1, y1, x2, y2 } => {
                    let mut pb = PathBuilder::new();
                    pb.move_to(x1 * PT_PER_MM, y1 * PT_PER_MM);
                    pb.line_to(x2 * PT_PER_MM, y2 * PT_PER_MM);
                    if let Some(path) = pb.finish() {
                        surface.set_fill(None);
                        surface.set_stroke(Some(stroke.clone()));
                        surface.draw_path(&path);
                    }
                }
            }
        }
        surface.finish();
        page.finish();
    }
    document
        .finish()
        .map_err(|e| ReportError::Pdf(e.to_string()))
}
