//! Symbol editor: draw lines, rectangles, circles and pins on a millimetre
//! grid; saving submits a `SaveSymbol` command.

use eframe::egui::{
    self, Align2, Color32, FontId, Key, PointerButton, Pos2, Sense, Stroke, Ui, Vec2,
};

use ec_command::Command;
use ec_i18n::Localizer;
use ec_model::{Model, ObjectKind, ObjectRef, SymbolDefId};
use ec_symbol::{Direction, Point, Shape, Symbol, SymbolPin};

use crate::editor::symbol_label;

/// Grid for shape points, and for pins (the sheet placement grid).
const SHAPE_GRID: f32 = 0.5;
const PIN_GRID: f32 = ec_schematic::GRID;
/// Half of the visible area in millimetres at zoom factor 1.
const VIEW_HALF_MM: f32 = 24.0;
const PICK_MM: f32 = 1.2;
const INK: Color32 = Color32::from_rgb(20, 20, 20);
const SELECTED: Color32 = Color32::from_rgb(255, 140, 0);
const PIN_COLOR: Color32 = Color32::from_rgb(30, 70, 170);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DrawTool {
    Select,
    Line,
    Rect,
    Circle,
    Pin,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Element {
    Shape(usize),
    Pin(usize),
}

struct Draft {
    /// Name under which the symbol was loaded.
    source: String,
    symbol: Symbol,
    dirty: bool,
}

pub struct SymbolEditor {
    draft: Option<Draft>,
    loaded_version: u64,
    tool: DrawTool,
    drag_start: Option<Point>,
    selected: Option<Element>,
    zoom: f32,
    new_name: String,
}

fn snap(p: Point, grid: f32) -> Point {
    Point::new((p.x / grid).round() * grid, (p.y / grid).round() * grid)
}

fn distance_to_segment(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
    };
    ((p.x - a.x - t * dx).powi(2) + (p.y - a.y - t * dy).powi(2)).sqrt()
}

fn shape_distance(shape: &Shape, p: Point) -> f32 {
    match shape {
        Shape::Line { from, to } => distance_to_segment(p, *from, *to),
        Shape::Rect { min, max } => {
            let c = [
                *min,
                Point::new(max.x, min.y),
                *max,
                Point::new(min.x, max.y),
            ];
            (0..4)
                .map(|k| distance_to_segment(p, c[k], c[(k + 1) % 4]))
                .fold(f32::MAX, f32::min)
        }
        Shape::Circle { center, radius } => {
            (((p.x - center.x).powi(2) + (p.y - center.y).powi(2)).sqrt() - radius).abs()
        }
    }
}

fn translate_shape(shape: &mut Shape, d: Point) {
    let mv = |p: &mut Point| {
        p.x += d.x;
        p.y += d.y;
    };
    match shape {
        Shape::Line { from, to } => {
            mv(from);
            mv(to);
        }
        Shape::Rect { min, max } => {
            mv(min);
            mv(max);
        }
        Shape::Circle { center, .. } => mv(center),
    }
}

/// The direction pointing away from the symbol origin.
fn outward(p: Point) -> Direction {
    if p.x.abs() > p.y.abs() {
        if p.x > 0.0 {
            Direction::Right
        } else {
            Direction::Left
        }
    } else if p.y > 0.0 {
        Direction::Down
    } else {
        Direction::Up
    }
}

fn next_pin_name(symbol: &Symbol) -> String {
    (1..)
        .map(|n: u32| n.to_string())
        .find(|n| symbol.pins.iter().all(|p| &p.name != n))
        .unwrap_or_default()
}

const DIRECTIONS: [(Direction, &str); 4] = [
    (Direction::Up, "direction-up"),
    (Direction::Down, "direction-down"),
    (Direction::Left, "direction-left"),
    (Direction::Right, "direction-right"),
];

impl SymbolEditor {
    pub fn new() -> Self {
        Self {
            draft: None,
            loaded_version: 0,
            tool: DrawTool::Select,
            drag_start: None,
            selected: None,
            zoom: 1.0,
            new_name: String::new(),
        }
    }

    fn load(&mut self, model: &Model, name: &str, version: u64) {
        if let Some(symbol) = model.symbol(name) {
            self.draft = Some(Draft {
                source: name.to_owned(),
                symbol: symbol.clone(),
                dirty: false,
            });
            self.loaded_version = version;
            self.selected = None;
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        model: &Model,
        version: u64,
        l: &Localizer,
    ) -> Option<Command> {
        // Follow model changes (save, undo) while the draft is unchanged.
        if let Some(draft) = &self.draft
            && !draft.dirty
            && self.loaded_version != version
        {
            let source = draft.source.clone();
            if model.symbol(&source).is_some() {
                self.load(model, &source, version);
            } else {
                self.draft = None;
            }
        }
        let mut command = None;
        egui::Panel::left("symbol-list")
            .resizable(true)
            .default_size(190.0)
            .show(ui, |ui| self.list_ui(ui, model, version, l));
        egui::CentralPanel::default().show(ui, |ui| {
            if self.draft.is_none() {
                ui.centered_and_justified(|ui| ui.weak(l.text("symbols-choose")));
                return;
            }
            command = self.header_ui(ui, model, l);
            self.pins_ui(ui, l);
            self.canvas_ui(ui, l);
        });
        command
    }

    fn list_ui(&mut self, ui: &mut Ui, model: &Model, version: u64, l: &Localizer) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_name)
                    .hint_text(l.text("symbols-new-name"))
                    .desired_width(110.0),
            );
            let name = self.new_name.trim().to_owned();
            if ui
                .add_enabled(
                    !name.is_empty() && model.symbol(&name).is_none(),
                    egui::Button::new(l.text("symbols-new")),
                )
                .clicked()
            {
                self.draft = Some(Draft {
                    source: name.clone(),
                    symbol: Symbol {
                        name,
                        letter_code: "X".into(),
                        shapes: Vec::new(),
                        pins: Vec::new(),
                    },
                    dirty: true,
                });
                self.new_name.clear();
                self.selected = None;
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for name in model.symbol_names() {
                let source = match (
                    model.symbol_def_by_name(&name).is_some(),
                    ec_symbol::get(&name).is_some(),
                ) {
                    (true, true) => "symbols-source-override",
                    (true, false) => "symbols-source-project",
                    _ => "symbols-source-builtin",
                };
                let current = self.draft.as_ref().is_some_and(|d| d.source == name);
                let label = format!("{}  ({})", symbol_label(l, &name), l.text(source));
                if ui.selectable_label(current, label).clicked() {
                    self.load(model, &name, version);
                }
            }
        });
    }

    fn header_ui(&mut self, ui: &mut Ui, model: &Model, l: &Localizer) -> Option<Command> {
        let mut command = None;
        let Some(draft) = &mut self.draft else {
            return None;
        };
        let used = model
            .symbol_instances
            .values()
            .filter(|i| i.symbol == draft.source)
            .count();
        let def = model.symbol_def_by_name(&draft.source).map(|d| d.id);
        ui.horizontal(|ui| {
            ui.label(l.text("symbols-name"));
            let response = ui.add_enabled(
                used == 0,
                egui::TextEdit::singleline(&mut draft.symbol.name).desired_width(120.0),
            );
            draft.dirty |= response.changed();
            ui.label(l.text("symbols-letter-code"));
            draft.dirty |= ui
                .add(egui::TextEdit::singleline(&mut draft.symbol.letter_code).desired_width(40.0))
                .changed();
            ui.label(l.tr("symbols-used", &[("count", used.into())]));
            ui.separator();
            if ui
                .add_enabled(draft.dirty, egui::Button::new(l.text("symbols-save")))
                .clicked()
            {
                command = Some(Command::SaveSymbol {
                    id: def.unwrap_or_else(SymbolDefId::generate),
                    symbol: draft.symbol.clone(),
                });
                draft.source = draft.symbol.name.clone();
                draft.dirty = false;
            }
            if ui
                .add_enabled(draft.dirty, egui::Button::new(l.text("symbols-revert")))
                .clicked()
            {
                draft.dirty = false;
                self.loaded_version = u64::MAX;
            }
            if ui
                .add_enabled(def.is_some(), egui::Button::new(l.text("symbols-delete")))
                .on_hover_text(l.text("symbols-delete-hint"))
                .clicked()
                && let Some(id) = def
            {
                command = Some(Command::Delete {
                    target: ObjectRef::new(ObjectKind::SymbolDef, id.as_uuid()),
                });
            }
        });
        ui.horizontal(|ui| {
            for (tool, id) in [
                (DrawTool::Select, "symbols-tool-select"),
                (DrawTool::Line, "symbols-tool-line"),
                (DrawTool::Rect, "symbols-tool-rect"),
                (DrawTool::Circle, "symbols-tool-circle"),
                (DrawTool::Pin, "symbols-tool-pin"),
            ] {
                if ui.selectable_label(self.tool == tool, l.text(id)).clicked() {
                    self.tool = tool;
                    self.drag_start = None;
                }
            }
        });
        ui.weak(l.text("symbols-hint"));
        command
    }

    fn pins_ui(&mut self, ui: &mut Ui, l: &Localizer) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        let mut remove = None;
        egui::CollapsingHeader::new(
            l.tr("symbols-pins", &[("count", draft.symbol.pins.len().into())]),
        )
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new("symbol-pins").striped(true).show(ui, |ui| {
                for (index, pin) in draft.symbol.pins.iter_mut().enumerate() {
                    draft.dirty |= ui
                        .add(egui::TextEdit::singleline(&mut pin.name).desired_width(50.0))
                        .changed();
                    ui.label(format!("{}, {}", pin.position.x, pin.position.y));
                    egui::ComboBox::from_id_salt(("pin-direction", index))
                        .selected_text(
                            l.text(
                                DIRECTIONS
                                    .iter()
                                    .find(|d| d.0 == pin.direction)
                                    .map_or("", |d| d.1),
                            ),
                        )
                        .show_ui(ui, |ui| {
                            for (direction, id) in DIRECTIONS {
                                draft.dirty |= ui
                                    .selectable_value(&mut pin.direction, direction, l.text(id))
                                    .changed();
                            }
                        });
                    if ui.small_button(l.text("symbols-remove-pin")).clicked() {
                        remove = Some(index);
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(index) = remove {
            draft.symbol.pins.remove(index);
            draft.dirty = true;
            self.selected = None;
        }
    }

    fn canvas_ui(&mut self, ui: &mut Ui, l: &Localizer) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::WHITE);
        let scale = rect.width().min(rect.height()) / (2.0 * VIEW_HALF_MM) * self.zoom;
        let center = rect.center();
        let to_screen = |p: Point| Pos2::new(center.x + p.x * scale, center.y + p.y * scale);
        let to_world = |p: Pos2| Point::new((p.x - center.x) / scale, (p.y - center.y) / scale);
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            self.zoom = (self.zoom * (scroll * 0.0015).exp()).clamp(0.3, 8.0);
        }

        // Grid: 1 mm, every 4 mm darker; origin cross.
        let half = (rect.width().max(rect.height()) / scale / 2.0).ceil() as i32 + 1;
        for k in -half..=half {
            let v = k as f32;
            let color = if k % 4 == 0 {
                Color32::from_gray(215)
            } else {
                Color32::from_gray(240)
            };
            if scale >= 4.0 || k % 4 == 0 {
                painter.line_segment(
                    [
                        to_screen(Point::new(v, -half as f32)),
                        to_screen(Point::new(v, half as f32)),
                    ],
                    Stroke::new(1.0, color),
                );
                painter.line_segment(
                    [
                        to_screen(Point::new(-half as f32, v)),
                        to_screen(Point::new(half as f32, v)),
                    ],
                    Stroke::new(1.0, color),
                );
            }
        }
        let o = to_screen(Point::default());
        painter.line_segment(
            [o - Vec2::X * 8.0, o + Vec2::X * 8.0],
            Stroke::new(1.0, Color32::from_rgb(200, 60, 60)),
        );
        painter.line_segment(
            [o - Vec2::Y * 8.0, o + Vec2::Y * 8.0],
            Stroke::new(1.0, Color32::from_rgb(200, 60, 60)),
        );

        let pointer = response.hover_pos().map(to_world);
        let Some(draft) = &mut self.draft else {
            return;
        };

        // Editing.
        if response.drag_started_by(PointerButton::Primary) {
            self.drag_start = ui.input(|i| i.pointer.press_origin()).map(to_world);
        }
        if response.drag_stopped_by(PointerButton::Primary)
            && let (Some(start), Some(end)) = (
                self.drag_start.take(),
                response.interact_pointer_pos().map(to_world),
            )
        {
            let (a, b) = (snap(start, SHAPE_GRID), snap(end, SHAPE_GRID));
            let shape = match self.tool {
                DrawTool::Line if a != b => Some(Shape::Line { from: a, to: b }),
                DrawTool::Rect if a.x != b.x && a.y != b.y => Some(Shape::Rect {
                    min: Point::new(a.x.min(b.x), a.y.min(b.y)),
                    max: Point::new(a.x.max(b.x), a.y.max(b.y)),
                }),
                DrawTool::Circle => {
                    let radius = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
                    (radius > 0.0).then_some(Shape::Circle { center: a, radius })
                }
                _ => None,
            };
            if let Some(shape) = shape {
                draft.symbol.shapes.push(shape);
                draft.dirty = true;
            } else if self.tool == DrawTool::Select
                && let Some(element) = self.selected
            {
                let grid = if matches!(element, Element::Pin(_)) {
                    PIN_GRID
                } else {
                    SHAPE_GRID
                };
                let d = snap(Point::new(end.x - start.x, end.y - start.y), grid);
                match element {
                    Element::Shape(i) => translate_shape(&mut draft.symbol.shapes[i], d),
                    Element::Pin(i) => {
                        let pin = &mut draft.symbol.pins[i];
                        pin.position = snap(
                            Point::new(pin.position.x + d.x, pin.position.y + d.y),
                            PIN_GRID,
                        );
                    }
                }
                draft.dirty |= d != Point::default();
            }
        }
        if response.clicked_by(PointerButton::Primary)
            && let Some(p) = response.interact_pointer_pos().map(to_world)
        {
            match self.tool {
                DrawTool::Pin => {
                    let position = snap(p, PIN_GRID);
                    if draft.symbol.pins.iter().all(|q| q.position != position) {
                        let name = next_pin_name(&draft.symbol);
                        draft.symbol.pins.push(SymbolPin {
                            name,
                            position,
                            direction: outward(position),
                        });
                        draft.dirty = true;
                    }
                }
                _ => {
                    let pin = draft.symbol.pins.iter().position(|q| {
                        ((q.position.x - p.x).powi(2) + (q.position.y - p.y).powi(2)).sqrt()
                            <= PICK_MM
                    });
                    let shape = draft
                        .symbol
                        .shapes
                        .iter()
                        .enumerate()
                        .map(|(i, s)| (i, shape_distance(s, p)))
                        .filter(|(_, d)| *d <= PICK_MM)
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|(i, _)| i);
                    self.selected = pin.map(Element::Pin).or(shape.map(Element::Shape));
                }
            }
        }
        if response.hovered()
            && ui.input(|i| i.key_pressed(Key::Delete))
            && !ui.ctx().memory(|m| m.focused().is_some())
            && let Some(element) = self.selected.take()
        {
            match element {
                Element::Shape(i) => {
                    draft.symbol.shapes.remove(i);
                }
                Element::Pin(i) => {
                    draft.symbol.pins.remove(i);
                }
            }
            draft.dirty = true;
        }

        // Drawing.
        let stroke = |selected| Stroke::new(2.0, if selected { SELECTED } else { INK });
        for (i, shape) in draft.symbol.shapes.iter().enumerate() {
            let s = stroke(self.selected == Some(Element::Shape(i)));
            match shape {
                Shape::Line { from, to } => {
                    painter.line_segment([to_screen(*from), to_screen(*to)], s);
                }
                Shape::Rect { min, max } => {
                    painter.rect_stroke(
                        egui::Rect::from_two_pos(to_screen(*min), to_screen(*max)),
                        0.0,
                        s,
                        egui::StrokeKind::Middle,
                    );
                }
                Shape::Circle { center, radius } => {
                    painter.circle_stroke(to_screen(*center), radius * scale, s);
                }
            }
        }
        for (i, pin) in draft.symbol.pins.iter().enumerate() {
            let color = if self.selected == Some(Element::Pin(i)) {
                SELECTED
            } else {
                PIN_COLOR
            };
            let at = to_screen(pin.position);
            let v = pin.direction.vector();
            painter.line_segment(
                [at, at + Vec2::new(v.x, v.y) * 10.0],
                Stroke::new(2.0, color),
            );
            painter.circle_filled(at, 3.5, color);
            painter.text(
                at + Vec2::new(6.0, -6.0),
                Align2::LEFT_BOTTOM,
                &pin.name,
                FontId::proportional(13.0),
                color,
            );
        }
        if let (Some(start), Some(p)) = (self.drag_start, pointer)
            && self.tool != DrawTool::Select
        {
            let (a, b) = (
                to_screen(snap(start, SHAPE_GRID)),
                to_screen(snap(p, SHAPE_GRID)),
            );
            let s = Stroke::new(1.5, SELECTED);
            match self.tool {
                DrawTool::Line => {
                    painter.line_segment([a, b], s);
                }
                DrawTool::Rect => {
                    painter.rect_stroke(
                        egui::Rect::from_two_pos(a, b),
                        0.0,
                        s,
                        egui::StrokeKind::Middle,
                    );
                }
                DrawTool::Circle => {
                    painter.circle_stroke(a, a.distance(b), s);
                }
                _ => {}
            }
        }
        if let Some(p) = pointer {
            painter.text(
                rect.left_bottom() + Vec2::new(8.0, -6.0),
                Align2::LEFT_BOTTOM,
                l.tr(
                    "symbols-position",
                    &[
                        ("x", f64::from(snap(p, SHAPE_GRID).x).into()),
                        ("y", f64::from(snap(p, SHAPE_GRID).y).into()),
                    ],
                ),
                FontId::proportional(12.0),
                Color32::GRAY,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_point_outward_and_get_free_names() {
        assert_eq!(outward(Point::new(0.0, -8.0)), Direction::Up);
        assert_eq!(outward(Point::new(8.0, 4.0)), Direction::Right);
        let coil = ec_symbol::get("terminal").unwrap();
        assert_eq!(next_pin_name(coil), "3");
        assert!(
            shape_distance(
                &Shape::Circle {
                    center: Point::default(),
                    radius: 2.0
                },
                Point::new(2.5, 0.0)
            ) <= 0.5 + f32::EPSILON
        );
    }
}
