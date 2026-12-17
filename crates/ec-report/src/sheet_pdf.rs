//! Schematic sheets as PDF: one page per sheet at 1:1 scale, drawn from the
//! same geometry as the editor, with one bookmark per sheet.

use krilla::Document;
use krilla::color::rgb;
use krilla::destination::XyzDestination;
use krilla::geom::{PathBuilder, Point as PdfPoint};
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, LineCap, LineJoin, Stroke};
use krilla::text::TextDirection;

use ec_model::{Model, Sheet, SheetId, WireEnd};
use ec_schematic::{self as sch, Anchor, TextRole};
use ec_symbol::{Point, Shape};

use crate::error::ReportError;
use crate::pdf::{Measure, PdfFont, measure_with};

const PT_PER_MM: f32 = 72.0 / 25.4;
const SYMBOL: [u8; 3] = [20, 20, 20];
const WIRE: [u8; 3] = [30, 70, 170];
const FRAME: [u8; 3] = [150, 150, 150];
const ERROR: [u8; 3] = [210, 40, 40];
const SYMBOL_WIDTH: f32 = 0.35;
const WIRE_WIDTH: f32 = 0.35;
const FRAME_WIDTH: f32 = 0.25;
const ARROW: f32 = 2.0;
/// Font size (em) per millimetre of character height, as in the editor.
const EM_PER_HEIGHT: f32 = 1.0 / 0.72;

fn text_color(role: TextRole) -> [u8; 3] {
    match role {
        TextRole::Frame => [110, 110, 110],
        TextRole::Designation => [150, 20, 20],
        TextRole::PinName => [70, 70, 70],
        TextRole::CrossReference => [20, 110, 40],
    }
}

/// A drawing operation in millimetres, y pointing down.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Mark {
    Line {
        a: Point,
        b: Point,
        width: f32,
        color: [u8; 3],
    },
    Circle {
        center: Point,
        radius: f32,
        width: f32,
        color: [u8; 3],
    },
    /// Text whose baseline starts at (`x`, `y`); `size` in points.
    Text {
        x: f32,
        y: f32,
        size: f32,
        text: String,
        color: [u8; 3],
    },
}

pub(crate) struct SheetLayout {
    pub bookmark: String,
    pub width: f32,
    pub height: f32,
    pub marks: Vec<Mark>,
}

fn arrow(marks: &mut Vec<Mark>, tip: Point, from: Point) {
    let (dx, dy) = (tip.x - from.x, tip.y - from.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len == 0.0 {
        return;
    }
    let (ux, uy) = (dx / len * ARROW, dy / len * ARROW);
    for (nx, ny) in [(-uy, ux), (uy, -ux)] {
        marks.push(Mark::Line {
            a: Point::new(tip.x - ux + nx * 0.6, tip.y - uy + ny * 0.6),
            b: tip,
            width: WIRE_WIDTH,
            color: WIRE,
        });
    }
}

/// Lays out one sheet. `middle` is the distance from the vertical centre of
/// a line of text to its baseline, per point of font size, in millimetres.
pub(crate) fn layout_sheet(
    model: &Model,
    sheet: &Sheet,
    measure: &Measure<'_>,
    middle: f32,
) -> SheetLayout {
    let mut marks = Vec::new();
    let mut line = |a, b, width, color| marks.push(Mark::Line { a, b, width, color });
    for (a, b) in sch::frame(model, sheet).lines {
        line(a, b, FRAME_WIDTH, FRAME);
    }
    for instance in model.instances_on(sheet.id) {
        let at = |p: Point| sch::to_sheet(instance, p);
        let Some(symbol) = sch::symbol_of(model, instance) else {
            let b = sch::instance_bounds(model, instance);
            let corners = [
                b.min,
                Point::new(b.max.x, b.min.y),
                b.max,
                Point::new(b.min.x, b.max.y),
            ];
            for k in 0..4 {
                line(corners[k], corners[(k + 1) % 4], SYMBOL_WIDTH, ERROR);
            }
            line(b.min, b.max, SYMBOL_WIDTH, ERROR);
            continue;
        };
        for shape in &symbol.shapes {
            match shape {
                Shape::Line { from, to } => line(at(*from), at(*to), SYMBOL_WIDTH, SYMBOL),
                Shape::Rect { min, max } => {
                    let c = [
                        *min,
                        Point::new(max.x, min.y),
                        *max,
                        Point::new(min.x, max.y),
                    ];
                    for k in 0..4 {
                        line(at(c[k]), at(c[(k + 1) % 4]), SYMBOL_WIDTH, SYMBOL);
                    }
                }
                Shape::Circle { .. } => {}
            }
        }
    }
    for instance in model.instances_on(sheet.id) {
        if let Some(symbol) = sch::symbol_of(model, instance) {
            for shape in &symbol.shapes {
                if let Shape::Circle { center, radius } = shape {
                    marks.push(Mark::Circle {
                        center: sch::to_sheet(instance, *center),
                        radius: *radius,
                        width: SYMBOL_WIDTH,
                        color: SYMBOL,
                    });
                }
            }
        }
    }
    for wire in model.wires_on(sheet.id) {
        let Some(path) = sch::wire_path(model, wire) else {
            continue;
        };
        for segment in path.windows(2) {
            marks.push(Mark::Line {
                a: segment[0],
                b: segment[1],
                width: WIRE_WIDTH,
                color: WIRE,
            });
        }
        if let (WireEnd::OffSheet { .. }, [.., before, last]) = (wire.to, path.as_slice()) {
            arrow(&mut marks, *last, *before);
        }
        if let (WireEnd::OffSheet { .. }, [first, after, ..]) = (wire.from, path.as_slice()) {
            arrow(&mut marks, *first, *after);
        }
    }
    for text in sch::sheet_texts(model, sheet.id) {
        if text.text.is_empty() {
            continue;
        }
        let size = text.height * EM_PER_HEIGHT * PT_PER_MM;
        let width = measure(&text.text, size);
        let x = match text.anchor {
            Anchor::LeftCenter => text.position.x,
            Anchor::Center => text.position.x - width / 2.0,
            Anchor::RightCenter => text.position.x - width,
        };
        marks.push(Mark::Text {
            x,
            y: text.position.y + middle * size,
            size,
            text: text.text,
            color: text_color(text.role),
        });
    }
    SheetLayout {
        bookmark: format!("{} {}", sheet.number, sheet.title)
            .trim()
            .to_owned(),
        width: sheet.width_mm,
        height: sheet.height_mm,
        marks,
    }
}

fn stroke(width: f32, color: [u8; 3]) -> Stroke {
    Stroke {
        paint: rgb::Color::new(color[0], color[1], color[2]).into(),
        width: width * PT_PER_MM,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        opacity: NormalizedF32::ONE,
        ..Default::default()
    }
}

/// Bézier approximation of a circle (four quarter arcs), in points.
fn circle(pb: &mut PathBuilder, cx: f32, cy: f32, r: f32) {
    const K: f32 = 0.552_284_8;
    let k = r * K;
    pb.move_to(cx + r, cy);
    pb.cubic_to(cx + r, cy + k, cx + k, cy + r, cx, cy + r);
    pb.cubic_to(cx - k, cy + r, cx - r, cy + k, cx - r, cy);
    pb.cubic_to(cx - r, cy - k, cx - k, cy - r, cx, cy - r);
    pb.cubic_to(cx + k, cy - r, cx + r, cy - k, cx + r, cy);
    pb.close();
}

/// Writes the given sheets (in the given order) as a PDF document.
pub fn sheets_to_pdf(
    model: &Model,
    sheets: &[SheetId],
    font: &PdfFont,
) -> Result<Vec<u8>, ReportError> {
    let sheets: Vec<&Sheet> = sheets.iter().filter_map(|s| model.sheets.get(s)).collect();
    if sheets.is_empty() {
        return Err(ReportError::NoSheets);
    }
    let face =
        ttf_parser::Face::parse(&font.data, font.index).map_err(|_| ReportError::InvalidFont)?;
    let measure = measure_with(&face);
    let per_em = f32::from(face.units_per_em());
    // Baseline below the centre of the line box (ascender above, descender below).
    let middle =
        (f32::from(face.ascender()) + f32::from(face.descender())) / 2.0 / per_em / PT_PER_MM;

    let mut document = Document::new();
    document.set_metadata(
        Metadata::new().title(format!("{} – {}", model.project.code, model.project.name)),
    );
    let mut outline = Outline::new();
    for (index, sheet) in sheets.into_iter().enumerate() {
        let layout = layout_sheet(model, sheet, &measure, middle);
        let settings = PageSettings::from_wh(layout.width * PT_PER_MM, layout.height * PT_PER_MM)
            .ok_or_else(|| ReportError::Pdf("page size".into()))?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        for mark in &layout.marks {
            match mark {
                Mark::Line { a, b, width, color } => {
                    let mut pb = PathBuilder::new();
                    pb.move_to(a.x * PT_PER_MM, a.y * PT_PER_MM);
                    pb.line_to(b.x * PT_PER_MM, b.y * PT_PER_MM);
                    if let Some(path) = pb.finish() {
                        surface.set_fill(None);
                        surface.set_stroke(Some(stroke(*width, *color)));
                        surface.draw_path(&path);
                    }
                }
                Mark::Circle {
                    center,
                    radius,
                    width,
                    color,
                } => {
                    let mut pb = PathBuilder::new();
                    circle(
                        &mut pb,
                        center.x * PT_PER_MM,
                        center.y * PT_PER_MM,
                        radius * PT_PER_MM,
                    );
                    if let Some(path) = pb.finish() {
                        surface.set_fill(None);
                        surface.set_stroke(Some(stroke(*width, *color)));
                        surface.draw_path(&path);
                    }
                }
                Mark::Text {
                    x,
                    y,
                    size,
                    text,
                    color,
                } => {
                    surface.set_stroke(None);
                    surface.set_fill(Some(Fill {
                        paint: rgb::Color::new(color[0], color[1], color[2]).into(),
                        ..Default::default()
                    }));
                    surface.draw_text(
                        PdfPoint::from_xy(x * PT_PER_MM, y * PT_PER_MM),
                        font.font.clone(),
                        *size,
                        text,
                        false,
                        TextDirection::Auto,
                    );
                }
            }
        }
        surface.finish();
        page.finish();
        outline.push_child(OutlineNode::new(
            layout.bookmark,
            XyzDestination::new(index, PdfPoint::from_xy(0.0, 0.0)),
        ));
    }
    document.set_outline(outline);
    document
        .finish()
        .map_err(|e| ReportError::Pdf(e.to_string()))
}
