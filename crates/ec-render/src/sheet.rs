//! Sheet scene: turns schematic geometry into one mesh plus positioned texts.

use ec_model::{Model, SheetId, WireEnd};
use ec_schematic::{self as sch, Anchor, Text};
use ec_symbol::{Bounds, Point, Shape};

use crate::{Color, Mesh, SpatialIndex};

pub const SYMBOL_COLOR: Color = Color::rgb(20, 20, 20);
pub const WIRE_COLOR: Color = Color::rgb(30, 70, 170);
pub const FRAME_COLOR: Color = Color::rgb(150, 150, 150);
pub const ERROR_COLOR: Color = Color::rgb(210, 40, 40);

const SYMBOL_WIDTH: f32 = 0.35;
const WIRE_WIDTH: f32 = 0.35;
const FRAME_WIDTH: f32 = 0.25;
const ARROW: f32 = 2.0;

/// Everything needed to draw one sheet.
pub struct SheetScene {
    pub mesh: Mesh,
    pub texts: Vec<Text>,
    /// Approximate text extents, for viewport culling.
    pub text_index: SpatialIndex,
    pub bounds: Bounds,
}

/// Estimated extent of a text (proportional font, average glyph width 0.6 × height).
pub fn text_bounds(text: &Text) -> Bounds {
    let width = text.text.chars().count() as f32 * text.height * 0.6;
    let x0 = match text.anchor {
        Anchor::LeftCenter => text.position.x,
        Anchor::Center => text.position.x - width / 2.0,
        Anchor::RightCenter => text.position.x - width,
    };
    Bounds {
        min: Point::new(x0, text.position.y - text.height / 2.0),
        max: Point::new(x0 + width, text.position.y + text.height / 2.0),
    }
}

fn arrow(mesh: &mut Mesh, tip: Point, from: Point, color: Color) {
    let (dx, dy) = (tip.x - from.x, tip.y - from.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len == 0.0 {
        return;
    }
    let (ux, uy) = (dx / len * ARROW, dy / len * ARROW);
    for (nx, ny) in [(-uy, ux), (uy, -ux)] {
        let base = Point::new(tip.x - ux + nx * 0.6, tip.y - uy + ny * 0.6);
        mesh.line(base, tip, WIRE_WIDTH, color);
    }
}

pub fn build_sheet(model: &Model, sheet_id: SheetId) -> SheetScene {
    let mut mesh = Mesh::default();
    let Some(sheet) = model.sheets.get(&sheet_id) else {
        return SheetScene {
            mesh,
            texts: Vec::new(),
            text_index: SpatialIndex::new(50.0),
            bounds: Bounds::EMPTY,
        };
    };
    for (a, b) in sch::frame(model, sheet).lines {
        mesh.line(a, b, FRAME_WIDTH, FRAME_COLOR);
    }
    for instance in model.instances_on(sheet_id) {
        let at = |p: Point| sch::to_sheet(instance, p);
        match sch::symbol_of(model, instance) {
            Some(symbol) => {
                for shape in &symbol.shapes {
                    match shape {
                        Shape::Line { from, to } => {
                            mesh.line(at(*from), at(*to), SYMBOL_WIDTH, SYMBOL_COLOR)
                        }
                        Shape::Rect { min, max } => {
                            let corners = [
                                *min,
                                Point::new(max.x, min.y),
                                *max,
                                Point::new(min.x, max.y),
                            ];
                            for k in 0..4 {
                                mesh.line(
                                    at(corners[k]),
                                    at(corners[(k + 1) % 4]),
                                    SYMBOL_WIDTH,
                                    SYMBOL_COLOR,
                                );
                            }
                        }
                        Shape::Circle { center, radius } => {
                            mesh.circle_outline(at(*center), *radius, SYMBOL_WIDTH, SYMBOL_COLOR)
                        }
                    }
                }
            }
            None => {
                let b = sch::instance_bounds(model, instance);
                mesh.rect_outline(b.min, b.max, SYMBOL_WIDTH, ERROR_COLOR);
                mesh.line(b.min, b.max, SYMBOL_WIDTH, ERROR_COLOR);
            }
        }
    }
    for wire in model.wires_on(sheet_id) {
        let Some(path) = sch::wire_path(model, wire) else {
            continue;
        };
        for segment in path.windows(2) {
            mesh.line(segment[0], segment[1], WIRE_WIDTH, WIRE_COLOR);
        }
        if let (WireEnd::OffSheet { .. }, [.., before, last]) = (wire.to, path.as_slice()) {
            arrow(&mut mesh, *last, *before, WIRE_COLOR);
        }
        if let (WireEnd::OffSheet { .. }, [first, after, ..]) = (wire.from, path.as_slice()) {
            arrow(&mut mesh, *first, *after, WIRE_COLOR);
        }
    }
    let texts = sch::sheet_texts(model, sheet_id);
    let mut text_index = SpatialIndex::new(50.0);
    for text in &texts {
        text_index.insert(text_bounds(text));
    }
    SheetScene {
        mesh,
        texts,
        text_index,
        bounds: Bounds {
            min: Point::new(0.0, 0.0),
            max: Point::new(sheet.width_mm, sheet.height_mm),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ec_model::*;

    #[test]
    fn a_sheet_scene_contains_frame_symbols_wires_and_texts() {
        let mut model = Model::new(Project {
            id: ProjectId::generate(),
            rev: 1,
            code: "T".into(),
            name: String::new(),
        });
        let sheet = SheetId::generate();
        model.put(Object::Sheet(Sheet {
            id: sheet,
            rev: 1,
            number: 1,
            title: "Test".into(),
            function: None,
            width_mm: 420.0,
            height_mm: 297.0,
            columns: 10,
        }));
        let empty = build_sheet(&model, sheet);
        let frame_triangles = empty.mesh.triangle_count();
        assert!(frame_triangles > 0);

        let device = DeviceId::generate();
        model.put(Object::Device(Device {
            id: device,
            rev: 1,
            tag: "K1".into(),
            placement: Placement::default(),
            article: None,
            description: String::new(),
            attributes: Default::default(),
        }));
        model.put(Object::SymbolInstance(SymbolInstance {
            id: SymbolInstanceId::generate(),
            rev: 1,
            sheet,
            device,
            symbol: "coil".into(),
            x: 50.0,
            y: 50.0,
            rotation: 0,
            role: SymbolRole::Main,
            pins: vec![None, None],
        }));
        let scene = build_sheet(&model, sheet);
        assert_eq!(scene.mesh.triangle_count(), frame_triangles + 6 * 2);
        assert!(scene.texts.iter().any(|t| t.text == "-K1"));
        assert_eq!(scene.text_index.len(), scene.texts.len());
        assert_eq!(scene.bounds.width(), 420.0);
    }
}
