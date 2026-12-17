//! Schematic sheets: one page per sheet, one master per symbol.

use std::collections::HashMap;

use ec_i18n::Localizer;
use ec_model::{Model, Sheet, SymbolInstanceId, WireEnd};
use ec_rules::designation;
use ec_schematic::{self as sch, TextRole};
use ec_symbol::{Point, Shape, Symbol};

use crate::drawing::{
    ConnectorItem, DataField, Drawing, End, Item, LinesItem, Master, Page, Rgb, SymbolItem,
    TextItem, rect,
};

const SYMBOL: Rgb = Rgb(20, 20, 20);
const WIRE: Rgb = Rgb(30, 70, 170);
const FRAME: Rgb = Rgb(150, 150, 150);
const ERROR: Rgb = Rgb(210, 40, 40);
const SYMBOL_WIDTH: f32 = 0.35;
const WIRE_WIDTH: f32 = 0.35;
const FRAME_WIDTH: f32 = 0.25;
const ARROW: f32 = 2.0;

fn text_color(role: TextRole) -> Rgb {
    match role {
        TextRole::Frame => Rgb(110, 110, 110),
        TextRole::Designation => Rgb(150, 20, 20),
        TextRole::PinName => Rgb(70, 70, 70),
        TextRole::CrossReference => Rgb(20, 110, 40),
    }
}

fn symbol_master(symbol: &Symbol) -> Master {
    let mut polylines = Vec::new();
    let mut circles = Vec::new();
    for shape in &symbol.shapes {
        match shape {
            Shape::Line { from, to } => polylines.push(vec![*from, *to]),
            Shape::Rect { min, max } => polylines.push(rect(*min, *max)),
            Shape::Circle { center, radius } => circles.push((*center, *radius)),
        }
    }
    Master {
        name: symbol.name.clone(),
        polylines,
        circles,
        connections: symbol.pins.iter().map(|p| p.position).collect(),
        color: SYMBOL,
        line_width: SYMBOL_WIDTH,
    }
}

/// A crossed box standing in for a symbol missing from the library.
fn unknown_master() -> Master {
    let (min, max) = (Point::new(-2.0, -2.0), Point::new(2.0, 2.0));
    Master {
        name: String::new(),
        polylines: vec![rect(min, max), vec![min, max]],
        circles: Vec::new(),
        connections: Vec::new(),
        color: ERROR,
        line_width: SYMBOL_WIDTH,
    }
}

fn arrow(tip: Point, from: Point) -> Vec<Vec<Point>> {
    let (dx, dy) = (tip.x - from.x, tip.y - from.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len == 0.0 {
        return Vec::new();
    }
    let (ux, uy) = (dx / len * ARROW, dy / len * ARROW);
    [(-uy, ux), (uy, -ux)]
        .into_iter()
        .map(|(nx, ny)| {
            vec![
                Point::new(tip.x - ux + nx * 0.6, tip.y - uy + ny * 0.6),
                tip,
            ]
        })
        .collect()
}

fn to_item(text: &sch::Text) -> TextItem {
    TextItem::new(text.position, text.height, text.text.as_str(), text.anchor)
        .color(text_color(text.role))
}

fn sheet_page(model: &Model, sheet: &Sheet, drawing: &mut Drawing, l: &Localizer) -> Page {
    let mut items = Vec::new();
    items.push(Item::Lines(LinesItem {
        lines: sch::frame(model, sheet)
            .lines
            .into_iter()
            .map(|(a, b)| vec![a, b])
            .collect(),
        color: FRAME,
        line_width: FRAME_WIDTH,
    }));
    let mut owned: HashMap<SymbolInstanceId, Vec<TextItem>> = HashMap::new();
    for text in sch::sheet_texts(model, sheet.id) {
        match text.owner {
            Some(owner) => owned.entry(owner).or_default().push(to_item(&text)),
            None => items.push(Item::Text(to_item(&text))),
        }
    }
    let mut keys = HashMap::new();
    for (key, instance) in model.instances_on(sheet.id).enumerate() {
        let key = key as u32;
        keys.insert(instance.id, key);
        let master = match model.symbol(&instance.symbol) {
            Some(symbol) => drawing.master(&symbol.name, || symbol_master(symbol)),
            None => drawing.master(&format!("? {}", instance.symbol), unknown_master),
        };
        let device = model.devices.get(&instance.device);
        let field = |name, label: &str, value: String| DataField {
            name,
            label: l.text(label),
            value,
        };
        let data = vec![
            field(
                "Designation",
                "visio-data-designation",
                device
                    .map(|d| designation::device(model, d))
                    .unwrap_or_default(),
            ),
            field(
                "Article",
                "visio-data-article",
                device
                    .and_then(|d| d.article)
                    .and_then(|a| model.articles.get(&a))
                    .map(|a| a.part_number.clone())
                    .unwrap_or_default(),
            ),
            field(
                "Description",
                "visio-data-description",
                device.map(|d| d.description.clone()).unwrap_or_default(),
            ),
        ];
        items.push(Item::Symbol(SymbolItem {
            key,
            master,
            position: Point::new(instance.x, instance.y),
            rotation: instance.rotation,
            data,
            texts: owned.remove(&instance.id).unwrap_or_default(),
        }));
    }
    for wire in model.wires_on(sheet.id) {
        let Some(path) = sch::wire_path(model, wire) else {
            continue;
        };
        let end = |end: &WireEnd| match end {
            WireEnd::Pin { instance, index } => {
                keys.get(instance).map_or(End::Free, |key| End::Glued {
                    key: *key,
                    index: *index,
                })
            }
            WireEnd::OffSheet { .. } => End::Free,
        };
        let mut arrows = Vec::new();
        if let (WireEnd::OffSheet { .. }, [.., before, last]) = (wire.to, path.as_slice()) {
            arrows.extend(arrow(*last, *before));
        }
        if let (WireEnd::OffSheet { .. }, [first, after, ..]) = (wire.from, path.as_slice()) {
            arrows.extend(arrow(*first, *after));
        }
        items.push(Item::Connector(ConnectorItem {
            from: end(&wire.from),
            to: end(&wire.to),
            path,
            color: WIRE,
            line_width: WIRE_WIDTH,
        }));
        if !arrows.is_empty() {
            items.push(Item::Lines(LinesItem {
                lines: arrows,
                color: WIRE,
                line_width: WIRE_WIDTH,
            }));
        }
    }
    Page {
        name: l
            .tr(
                "visio-page-sheet",
                &[
                    ("number", sheet.number.into()),
                    ("title", sheet.title.as_str().into()),
                ],
            )
            .trim()
            .to_owned(),
        width_mm: sheet.width_mm,
        height_mm: sheet.height_mm,
        items,
    }
}

/// Adds one page per schematic sheet, in sheet order.
pub fn add_sheets(model: &Model, drawing: &mut Drawing, l: &Localizer) {
    for sheet in model.sheets_in_order() {
        let page = sheet_page(model, sheet, drawing, l);
        drawing.pages.push(page);
    }
}
