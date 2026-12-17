//! Schematic editor canvas: GPU-rendered sheet, texts, and the Select /
//! Place / Wire tools. Every modification is returned as a command.

use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Key, PointerButton, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui,
};
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, RenderState, ScreenDescriptor};
use eframe::wgpu;

use ec_command::{Command, PinRef};
use ec_i18n::Localizer;
use ec_model::{
    ConnectionId, DeviceId, Model, ObjectKind, ObjectRef, Placement, SheetId, SymbolInstance,
    SymbolInstanceId, SymbolRole, WireId,
};
use ec_render::{Camera, Color, Point, SheetScene, build_sheet};
use ec_render_wgpu::SchematicRenderer;
use ec_rules::numbering;
use ec_schematic::{self as sch, Anchor, Hit, TextRole};
use ec_symbol::Shape;

const HIGHLIGHT: Color32 = Color32::from_rgb(255, 140, 0);
const RATSNEST: Color32 = Color32::from_rgb(210, 40, 40);
const PIN_TOLERANCE_PX: f32 = 6.0;
const MAX_TEXTS: usize = 4_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Place,
    Wire,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Selection {
    Device(DeviceId),
    Instance(SymbolInstanceId),
    Wire(WireId),
}

impl Selection {
    pub fn device(self, model: &Model) -> Option<DeviceId> {
        match self {
            Selection::Device(d) => Some(d),
            Selection::Instance(i) => model.symbol_instances.get(&i).map(|i| i.device),
            Selection::Wire(_) => None,
        }
    }
}

pub enum Action {
    Execute(Command),
    Select(Option<Selection>),
}

pub struct EditorInput<'a> {
    pub model: &'a Model,
    pub sheet: SheetId,
    pub version: u64,
    pub selection: Option<Selection>,
    pub l: &'a Localizer,
}

enum Drag {
    Symbol {
        instance: SymbolInstanceId,
        /// Instance position minus the pointer position at drag start.
        offset: Point,
    },
    Segment {
        wire: WireId,
        index: usize,
        start: Point,
        path: Vec<Point>,
    },
}

/// The object deleted by the Delete key for a selection on the canvas;
/// `with_connection` deletes a wire together with its connection.
pub fn delete_target(
    model: &Model,
    selection: Option<Selection>,
    with_connection: bool,
) -> Option<ObjectRef> {
    match selection? {
        Selection::Instance(i) => Some(ObjectRef::new(ObjectKind::SymbolInstance, i.as_uuid())),
        Selection::Wire(w) if with_connection => model
            .wires
            .get(&w)
            .map(|w| ObjectRef::new(ObjectKind::Connection, w.connection.as_uuid())),
        Selection::Wire(w) => Some(ObjectRef::new(ObjectKind::Wire, w.as_uuid())),
        Selection::Device(_) => None,
    }
}

/// Display name of a symbol: translated for built-in symbols, else its name.
pub fn symbol_label(l: &Localizer, name: &str) -> String {
    let id = format!("symbol-{name}");
    if l.has(&id) {
        l.text(&id)
    } else {
        name.to_owned()
    }
}

/// Sheet coordinate rounded to 0.1 mm for display (never `-0`).
fn one_decimal(value: f32) -> f64 {
    (f64::from(value) * 10.0).round() / 10.0 + 0.0
}

fn snap_delta(d: Point) -> Point {
    sch::snap(d)
}

pub struct Editor {
    render_state: Option<RenderState>,
    camera: Camera,
    fitted: Option<SheetId>,
    pub tool: Tool,
    pub place_symbol: String,
    pub place_rotation: u16,
    /// Place the symbol as a further representation of the selected device.
    pub place_for_selected: bool,
    wire_start: Option<PinRef>,
    drag: Option<Drag>,
    scene: Option<(SheetId, u64, SheetScene)>,
    /// Undrawn connections with both pins on the current sheet.
    ratsnest: Vec<(Point, Point)>,
    pub cpu_reference: bool,
    cpu_texture: Option<TextureHandle>,
}

struct PaintCamera(Camera);

impl CallbackTrait for PaintCamera {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(renderer) = resources.get::<SchematicRenderer>() {
            renderer.prepare(queue, &self.0);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        if let Some(renderer) = resources.get::<SchematicRenderer>() {
            renderer.paint(pass);
        }
    }
}

fn text_color(role: TextRole) -> Color32 {
    match role {
        TextRole::Frame => Color32::from_gray(110),
        TextRole::Designation => Color32::from_rgb(150, 20, 20),
        TextRole::PinName => Color32::from_gray(70),
        TextRole::CrossReference => Color32::from_rgb(20, 110, 40),
    }
}

/// Smallest on-screen character height at which a text role is drawn.
fn min_text_px(role: TextRole) -> f32 {
    match role {
        TextRole::Frame => 4.0,
        _ => 6.0,
    }
}

impl Editor {
    pub fn new(render_state: Option<RenderState>) -> Self {
        Self {
            cpu_reference: render_state.is_none(),
            render_state,
            camera: Camera {
                center: Point::default(),
                zoom: 1.0,
                viewport: [1.0, 1.0],
            },
            fitted: None,
            tool: Tool::Select,
            place_symbol: "coil".into(),
            place_rotation: 0,
            place_for_selected: false,
            wire_start: None,
            drag: None,
            scene: None,
            ratsnest: Vec::new(),
            cpu_texture: None,
        }
    }

    pub fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.wire_start = None;
        self.drag = None;
    }

    pub fn request_fit(&mut self) {
        self.fitted = None;
    }

    pub fn gpu_available(&self) -> bool {
        self.render_state.is_some()
    }

    pub fn triangle_count(&self) -> usize {
        self.scene
            .as_ref()
            .map_or(0, |(_, _, s)| s.mesh.triangle_count())
    }

    /// Shows a symbol instance: switches to its sheet without re-fitting,
    /// centres it and zooms in far enough to read its texts.
    pub fn show(&mut self, model: &Model, instance: SymbolInstanceId) {
        if let Some(i) = model.symbol_instances.get(&instance) {
            self.fitted = Some(i.sheet);
            self.camera.center = sch::instance_bounds(model, i).center();
            self.camera.zoom = self.camera.zoom.max(4.0);
        }
    }

    fn ensure_scene(&mut self, input: &EditorInput<'_>) {
        let current = self
            .scene
            .as_ref()
            .is_some_and(|(s, v, _)| *s == input.sheet && *v == input.version);
        if current {
            return;
        }
        let model = input.model;
        let scene = build_sheet(model, input.sheet);
        if let Some(rs) = &self.render_state
            && let Some(renderer) = rs
                .renderer
                .write()
                .callback_resources
                .get_mut::<SchematicRenderer>()
        {
            renderer.upload(&rs.device, &scene.mesh);
        }
        let point = |(instance, index): (SymbolInstanceId, u32)| {
            let i = model.symbol_instances.get(&instance)?;
            if i.sheet != input.sheet {
                return None;
            }
            sch::pin_point(model, i, index).map(|(p, _)| p)
        };
        self.ratsnest = sch::undrawn_connections(model)
            .into_iter()
            .filter_map(|u| Some((point(u.from)?, point(u.to)?)))
            .collect();
        self.scene = Some((input.sheet, input.version, scene));
    }

    fn to_screen(&self, origin: Pos2, p: Point) -> Pos2 {
        let s = self.camera.world_to_screen(p);
        Pos2::new(origin.x + s.x, origin.y + s.y)
    }

    fn toolbar(&mut self, ui: &mut Ui, input: &EditorInput<'_>) -> Option<Action> {
        let l = input.l;
        let mut action = None;
        ui.horizontal(|ui| {
            if self.tool == Tool::Place {
                ui.label(l.text("tool-symbol"));
                egui::ComboBox::from_id_salt("place-symbol")
                    .selected_text(symbol_label(l, &self.place_symbol))
                    .show_ui(ui, |ui| {
                        for name in input.model.symbol_names() {
                            let label = symbol_label(l, &name);
                            ui.selectable_value(&mut self.place_symbol, name, label);
                        }
                    });
                ui.label(l.tr(
                    "tool-rotation",
                    &[("degrees", u32::from(self.place_rotation).into())],
                ));
                let device = input.selection.and_then(|s| s.device(input.model));
                ui.add_enabled_ui(device.is_some(), |ui| {
                    ui.checkbox(
                        &mut self.place_for_selected,
                        l.text("tool-place-for-selected"),
                    );
                });
                ui.separator();
            }
            let routed = match input.selection {
                Some(Selection::Wire(w)) => input
                    .model
                    .wires
                    .get(&w)
                    .filter(|w| !w.vertices.is_empty())
                    .map(|w| w.id),
                _ => None,
            };
            if let Some(wire) = routed
                && ui.button(l.text("tool-auto-route")).clicked()
            {
                action = Some(Action::Execute(Command::SetWireVertices {
                    wire,
                    vertices: Vec::new(),
                }));
            }
            let hint = match self.tool {
                Tool::Select => "hint-select",
                Tool::Place => "hint-place",
                Tool::Wire if self.wire_start.is_some() => "hint-wire-end",
                Tool::Wire => "hint-wire-start",
            };
            ui.add(egui::Label::new(egui::RichText::new(l.text(hint)).weak()).truncate())
                .on_hover_text(l.text(hint));
        });
        action
    }

    fn place_command(&self, input: &EditorInput<'_>, at: Point) -> (Command, SymbolInstanceId) {
        let id = SymbolInstanceId::generate();
        let place = |device| Command::PlaceSymbol {
            id,
            sheet: input.sheet,
            device,
            symbol: self.place_symbol.clone(),
            x: at.x,
            y: at.y,
            rotation: self.place_rotation,
        };
        let existing = input
            .selection
            .and_then(|s| s.device(input.model))
            .filter(|_| self.place_for_selected);
        let command = match existing {
            Some(device) => place(device),
            None => {
                let letters = input
                    .model
                    .symbol(&self.place_symbol)
                    .map(|s| s.letter_code.clone())
                    .unwrap_or_default();
                let placement = Placement {
                    function: input
                        .model
                        .sheets
                        .get(&input.sheet)
                        .and_then(|s| s.function),
                    ..Placement::default()
                };
                let device = DeviceId::generate();
                Command::Batch {
                    commands: vec![
                        Command::CreateDevice {
                            id: device,
                            tag: numbering::next_device_tag(input.model, &placement, &letters),
                            placement,
                            article: None,
                            description: String::new(),
                        },
                        place(device),
                    ],
                }
            }
        };
        (command, id)
    }

    /// Draws the outline of a symbol placed at `instance` with egui shapes.
    fn ghost(
        &self,
        painter: &egui::Painter,
        origin: Pos2,
        model: &Model,
        instance: &SymbolInstance,
    ) {
        let Some(symbol) = sch::symbol_of(model, instance) else {
            return;
        };
        let stroke = Stroke::new(1.5, HIGHLIGHT);
        let at = |p: Point| self.to_screen(origin, sch::to_sheet(instance, p));
        for shape in &symbol.shapes {
            match shape {
                Shape::Line { from, to } => {
                    painter.line_segment([at(*from), at(*to)], stroke);
                }
                Shape::Rect { min, max } => {
                    let c = [
                        *min,
                        Point::new(max.x, min.y),
                        *max,
                        Point::new(min.x, max.y),
                    ];
                    for k in 0..4 {
                        painter.line_segment([at(c[k]), at(c[(k + 1) % 4])], stroke);
                    }
                }
                Shape::Circle { center, radius } => {
                    painter.circle_stroke(at(*center), radius * self.camera.zoom, stroke);
                }
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, input: &EditorInput<'_>) -> Vec<Action> {
        let mut actions: Vec<Action> = self.toolbar(ui, input).into_iter().collect();
        self.ensure_scene(input);
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.camera.viewport = [rect.width().max(1.0), rect.height().max(1.0)];
        if self.fitted != Some(input.sheet) {
            if let Some((_, _, scene)) = &self.scene {
                self.camera.fit(scene.bounds.expand(5.0));
            }
            self.fitted = Some(input.sheet);
        }
        let origin = rect.min;
        let world_at = |camera: &Camera, p: Pos2| {
            camera.screen_to_world(Point::new(p.x - origin.x, p.y - origin.y))
        };
        let pointer = response.hover_pos().map(|p| world_at(&self.camera, p));
        let tolerance = PIN_TOLERANCE_PX / self.camera.zoom;
        let model = input.model;

        // Navigation.
        if response.dragged_by(PointerButton::Secondary)
            || response.dragged_by(PointerButton::Middle)
        {
            let d = response.drag_delta();
            self.camera.pan(d.x, d.y);
        }
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = (scroll * 0.0015).exp() * pinch;
            if let (Some(p), true) = (response.hover_pos(), (factor - 1.0).abs() > f32::EPSILON) {
                self.camera
                    .zoom_at(Point::new(p.x - origin.x, p.y - origin.y), factor);
            }
        }

        // Dragging symbols and wire segments (Select tool), else panning.
        if response.drag_started_by(PointerButton::Primary) && self.tool == Tool::Select {
            let start = ui
                .input(|i| i.pointer.press_origin())
                .map(|p| world_at(&self.camera, p));
            self.drag = start.and_then(|w| match sch::hit_test(model, input.sheet, w, tolerance) {
                Some(Hit::Instance(id) | Hit::Pin { instance: id, .. }) => {
                    let i = &model.symbol_instances[&id];
                    actions.push(Action::Select(Some(Selection::Instance(id))));
                    Some(Drag::Symbol {
                        instance: id,
                        offset: Point::new(i.x - w.x, i.y - w.y),
                    })
                }
                Some(Hit::Wire(id)) => {
                    let path = sch::wire_path(model, &model.wires[&id])?;
                    let index = sch::segment_at(&path, w, tolerance)?;
                    actions.push(Action::Select(Some(Selection::Wire(id))));
                    Some(Drag::Segment {
                        wire: id,
                        index,
                        start: w,
                        path,
                    })
                }
                None => None,
            });
        }
        if response.dragged_by(PointerButton::Primary) && self.drag.is_none() {
            let d = response.drag_delta();
            self.camera.pan(d.x, d.y);
        }
        if response.drag_stopped_by(PointerButton::Primary)
            && let Some(drag) = self.drag.take()
            && let Some(p) = response.interact_pointer_pos()
        {
            let w = world_at(&self.camera, p);
            match drag {
                Drag::Symbol { instance, offset } => {
                    let target = sch::snap(Point::new(w.x + offset.x, w.y + offset.y));
                    if let Some(i) = model.symbol_instances.get(&instance)
                        && (i.x != target.x || i.y != target.y)
                    {
                        actions.push(Action::Execute(Command::MoveSymbol {
                            instance,
                            x: target.x,
                            y: target.y,
                        }));
                    }
                }
                Drag::Segment {
                    wire,
                    index,
                    start,
                    path,
                } => {
                    let delta = snap_delta(Point::new(w.x - start.x, w.y - start.y));
                    if delta != Point::default()
                        && let Some(vertices) = sch::drag_segment(&path, index, delta)
                    {
                        actions.push(Action::Execute(Command::SetWireVertices { wire, vertices }));
                    }
                }
            }
        }

        // Clicks.
        if response.clicked_by(PointerButton::Primary)
            && let Some(w) = response
                .interact_pointer_pos()
                .map(|p| world_at(&self.camera, p))
        {
            let hit = sch::hit_test(model, input.sheet, w, tolerance);
            match self.tool {
                Tool::Select => actions.push(Action::Select(match hit {
                    Some(Hit::Instance(id) | Hit::Pin { instance: id, .. }) => {
                        Some(Selection::Instance(id))
                    }
                    Some(Hit::Wire(id)) => Some(Selection::Wire(id)),
                    None => None,
                })),
                Tool::Place => {
                    let (command, id) = self.place_command(input, sch::snap(w));
                    actions.push(Action::Execute(command));
                    actions.push(Action::Select(Some(Selection::Instance(id))));
                }
                Tool::Wire => match (hit, self.wire_start) {
                    (Some(Hit::Pin { instance, index }), None) => {
                        self.wire_start = Some(PinRef { instance, index });
                    }
                    (Some(Hit::Pin { instance, index }), Some(start)) => {
                        let end = PinRef { instance, index };
                        if end != start {
                            actions.push(Action::Execute(Command::DrawWire {
                                id: WireId::generate(),
                                second_id: WireId::generate(),
                                connection: ConnectionId::generate(),
                                from: start,
                                to: end,
                            }));
                        }
                        self.wire_start = None;
                    }
                    _ => self.wire_start = None,
                },
            }
        }

        // Keyboard.
        let typing = ui.ctx().memory(|m| m.focused().is_some());
        if response.hovered() && !typing {
            let (escape, delete, rotate, shift) = ui.input(|i| {
                (
                    i.key_pressed(Key::Escape),
                    i.key_pressed(Key::Delete),
                    i.key_pressed(Key::R),
                    i.modifiers.shift,
                )
            });
            if escape {
                self.wire_start = None;
                self.drag = None;
                self.tool = Tool::Select;
            }
            if delete && let Some(target) = delete_target(model, input.selection, shift) {
                actions.push(Action::Execute(Command::Delete { target }));
                actions.push(Action::Select(None));
            }
            if rotate {
                match (self.tool, input.selection) {
                    (Tool::Place, _) => self.place_rotation = (self.place_rotation + 90) % 360,
                    (Tool::Select, Some(Selection::Instance(id))) => {
                        if let Some(i) = model.symbol_instances.get(&id) {
                            actions.push(Action::Execute(Command::RotateSymbol {
                                instance: id,
                                rotation: (i.rotation + 90) % 360,
                            }));
                        }
                    }
                    _ => {}
                }
            }
        }

        // Painting.
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_gray(235));
        if let Some((_, _, scene)) = &self.scene {
            let min = self.to_screen(origin, scene.bounds.min);
            let max = self.to_screen(origin, scene.bounds.max);
            painter.rect_filled(Rect::from_min_max(min, max), 0.0, Color32::WHITE);
        }
        if self.cpu_reference {
            self.paint_cpu(ui, rect);
        } else {
            painter.add(egui_wgpu::Callback::new_paint_callback(
                rect,
                PaintCamera(self.camera),
            ));
        }
        for (a, b) in &self.ratsnest {
            painter.extend(egui::Shape::dashed_line(
                &[self.to_screen(origin, *a), self.to_screen(origin, *b)],
                Stroke::new(1.2, RATSNEST),
                6.0,
                4.0,
            ));
        }
        self.paint_texts(&painter, origin);
        self.paint_overlays(&painter, origin, input, pointer, tolerance);
        actions
    }

    fn paint_texts(&self, painter: &egui::Painter, origin: Pos2) {
        let Some((_, _, scene)) = &self.scene else {
            return;
        };
        let visible = scene.text_index.query(&self.camera.visible_bounds());
        if visible.len() > MAX_TEXTS {
            return;
        }
        for index in visible {
            let text = &scene.texts[index];
            let px = text.height * self.camera.zoom;
            if px < min_text_px(text.role) {
                continue;
            }
            let anchor = match text.anchor {
                Anchor::LeftCenter => Align2::LEFT_CENTER,
                Anchor::Center => Align2::CENTER_CENTER,
                Anchor::RightCenter => Align2::RIGHT_CENTER,
            };
            painter.text(
                self.to_screen(origin, text.position),
                anchor,
                &text.text,
                FontId::proportional((px / 0.72).min(64.0)),
                text_color(text.role),
            );
        }
    }

    fn polyline(&self, painter: &egui::Painter, origin: Pos2, path: &[Point], stroke: Stroke) {
        for s in path.windows(2) {
            painter.line_segment(
                [self.to_screen(origin, s[0]), self.to_screen(origin, s[1])],
                stroke,
            );
        }
    }

    fn instance_frame(
        &self,
        painter: &egui::Painter,
        origin: Pos2,
        model: &Model,
        i: &SymbolInstance,
    ) {
        let b = sch::instance_bounds(model, i);
        painter.rect_stroke(
            Rect::from_min_max(self.to_screen(origin, b.min), self.to_screen(origin, b.max))
                .expand(3.0),
            2.0,
            Stroke::new(2.0, HIGHLIGHT),
            StrokeKind::Outside,
        );
    }

    fn paint_overlays(
        &self,
        painter: &egui::Painter,
        origin: Pos2,
        input: &EditorInput<'_>,
        pointer: Option<Point>,
        tolerance: f32,
    ) {
        let model = input.model;
        let stroke = Stroke::new(2.0, HIGHLIGHT);
        match input.selection {
            Some(Selection::Instance(id)) => {
                if let Some(i) = model.symbol_instances.get(&id) {
                    self.instance_frame(painter, origin, model, i);
                }
            }
            Some(Selection::Device(d)) => {
                for i in model.instances_on(input.sheet).filter(|i| i.device == d) {
                    self.instance_frame(painter, origin, model, i);
                }
            }
            Some(Selection::Wire(id)) => {
                if let Some(path) = model.wires.get(&id).and_then(|w| sch::wire_path(model, w)) {
                    self.polyline(painter, origin, &path, stroke);
                }
            }
            None => {}
        }
        let Some(p) = pointer else {
            return;
        };
        match self.tool {
            Tool::Place => {
                let at = sch::snap(p);
                let ghost = SymbolInstance {
                    id: SymbolInstanceId::generate(),
                    rev: 0,
                    sheet: input.sheet,
                    device: DeviceId::generate(),
                    symbol: self.place_symbol.clone(),
                    x: at.x,
                    y: at.y,
                    rotation: self.place_rotation,
                    role: SymbolRole::Main,
                    pins: Vec::new(),
                };
                self.ghost(painter, origin, model, &ghost);
            }
            Tool::Wire => {
                if let Some(Hit::Pin { instance, index }) =
                    sch::hit_test(model, input.sheet, p, tolerance)
                    && let Some((q, _)) = model
                        .symbol_instances
                        .get(&instance)
                        .and_then(|i| sch::pin_point(model, i, index))
                {
                    painter.circle_stroke(self.to_screen(origin, q), PIN_TOLERANCE_PX, stroke);
                }
                if let Some(start) = self.wire_start
                    && let Some((q, _)) = model
                        .symbol_instances
                        .get(&start.instance)
                        .and_then(|i| sch::pin_point(model, i, start.index))
                {
                    painter.line_segment(
                        [self.to_screen(origin, q), self.to_screen(origin, p)],
                        Stroke::new(1.5, HIGHLIGHT),
                    );
                }
            }
            Tool::Select => match &self.drag {
                Some(Drag::Symbol { instance, offset }) => {
                    if let Some(i) = model.symbol_instances.get(instance) {
                        let at = sch::snap(Point::new(p.x + offset.x, p.y + offset.y));
                        let moved = SymbolInstance {
                            x: at.x,
                            y: at.y,
                            ..i.clone()
                        };
                        self.ghost(painter, origin, model, &moved);
                    }
                }
                Some(Drag::Segment {
                    index, start, path, ..
                }) => {
                    let delta = snap_delta(Point::new(p.x - start.x, p.y - start.y));
                    if let Some(vertices) = sch::drag_segment(path, *index, delta) {
                        let mut preview = vec![path[0]];
                        preview.extend(vertices.iter().map(|v| Point::new(v[0], v[1])));
                        preview.push(path[path.len() - 1]);
                        self.polyline(painter, origin, &preview, Stroke::new(1.5, HIGHLIGHT));
                    }
                }
                None => {}
            },
        }
        let location = model
            .sheets
            .get(&input.sheet)
            .map(|s| format!("/{}.{}", s.number, sch::column(s, p.x)))
            .unwrap_or_default();
        painter.text(
            painter.clip_rect().left_bottom() + egui::vec2(8.0, -6.0),
            Align2::LEFT_BOTTOM,
            input.l.tr(
                "canvas-position",
                &[
                    ("x", one_decimal(p.x).into()),
                    ("y", one_decimal(p.y).into()),
                    ("location", location.into()),
                    ("zoom", f64::from((self.camera.zoom * 100.0).round()).into()),
                ],
            ),
            FontId::proportional(12.0),
            Color32::GRAY,
        );
    }

    /// Draws the sheet with the CPU reference renderer (for visual comparison).
    fn paint_cpu(&mut self, ui: &mut Ui, rect: Rect) {
        let Some((_, _, scene)) = &self.scene else {
            return;
        };
        let ppp = ui.ctx().pixels_per_point();
        let (w, h) = (
            (rect.width() * ppp).round().max(1.0) as u32,
            (rect.height() * ppp).round().max(1.0) as u32,
        );
        let camera = Camera {
            zoom: self.camera.zoom * ppp,
            ..self.camera
        };
        let transparent = Color {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        };
        let image = ec_render_cpu::render(&scene.mesh, &camera, w, h, transparent);
        let rgba: Vec<u8> = image.pixels.iter().flatten().copied().collect();
        let color_image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        let texture = match &mut self.cpu_texture {
            Some(t) => {
                t.set(color_image, TextureOptions::NEAREST);
                t
            }
            None => self.cpu_texture.insert(ui.ctx().load_texture(
                "cpu-reference",
                color_image,
                TextureOptions::NEAREST,
            )),
        };
        ui.painter_at(rect).image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_is_shown_with_one_decimal() {
        let l = ec_i18n::Localizer::new("en-US", &crate::app::resources());
        let text = |x: f32, y: f32| {
            l.tr(
                "canvas-position",
                &[
                    ("x", one_decimal(x).into()),
                    ("y", one_decimal(y).into()),
                    ("location", "/1.10".into()),
                    ("zoom", 151.0.into()),
                ],
            )
        };
        assert_eq!(text(489.7, 156.9), "x 489.7  y 156.9  /1.10   Zoom 151 %");
        assert_eq!(text(490.0, 12.04), "x 490.0  y 12.0  /1.10   Zoom 151 %");
        assert_eq!(text(-0.03, 0.06), "x 0.0  y 0.1  /1.10   Zoom 151 %");
    }
}
