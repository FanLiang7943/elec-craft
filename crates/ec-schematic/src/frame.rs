//! Sheet frame: border, column strip with numbers, title block.

use ec_model::{Model, Sheet};
use ec_symbol::Point;

use crate::text::{Anchor, Text, TextRole};

/// Height of the column strip at the top of the sheet.
const STRIP: f32 = 5.0;
const TITLE_WIDTH: f32 = 140.0;
const TITLE_HEIGHT: f32 = 16.0;

pub struct FrameGeometry {
    pub lines: Vec<(Point, Point)>,
    pub texts: Vec<Text>,
}

pub fn frame(model: &Model, sheet: &Sheet) -> FrameGeometry {
    let (w, h) = (sheet.width_mm, sheet.height_mm);
    let p = Point::new;
    let mut lines = vec![
        (p(0.0, 0.0), p(w, 0.0)),
        (p(w, 0.0), p(w, h)),
        (p(w, h), p(0.0, h)),
        (p(0.0, h), p(0.0, 0.0)),
        (p(0.0, STRIP), p(w, STRIP)),
    ];
    let mut texts = Vec::new();
    let columns = sheet.columns.max(1);
    let col_w = w / columns as f32;
    for c in 0..columns {
        let x = c as f32 * col_w;
        if c > 0 {
            lines.push((p(x, 0.0), p(x, STRIP)));
        }
        texts.push(Text {
            position: p(x + col_w / 2.0, STRIP / 2.0),
            height: 3.0,
            text: (c + 1).to_string(),
            anchor: Anchor::Center,
            role: TextRole::Frame,
            owner: None,
        });
    }
    let (tx, ty) = ((w - TITLE_WIDTH).max(0.0), (h - TITLE_HEIGHT).max(0.0));
    lines.push((p(tx, ty), p(w, ty)));
    lines.push((p(tx, ty), p(tx, h)));
    lines.push((p(w - 25.0, ty), p(w - 25.0, h)));
    let total = model.sheets.len();
    texts.push(Text {
        position: p(tx + 3.0, ty + TITLE_HEIGHT / 2.0),
        height: 3.5,
        text: format!("{}  {}", model.project.code, sheet.title),
        anchor: Anchor::LeftCenter,
        role: TextRole::Frame,
        owner: None,
    });
    texts.push(Text {
        position: p(w - 12.5, ty + TITLE_HEIGHT / 2.0),
        height: 3.5,
        text: format!("{}/{total}", sheet.number),
        anchor: Anchor::Center,
        role: TextRole::Frame,
        owner: None,
    });
    FrameGeometry { lines, texts }
}
