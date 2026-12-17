use ec_model::*;
use ec_symbol::{Direction, Point};

use crate::*;

struct Fixture {
    model: Model,
}

impl Fixture {
    fn new() -> Self {
        Self {
            model: Model::new(Project {
                id: ProjectId::generate(),
                rev: 1,
                code: "T".into(),
                name: "Test".into(),
            }),
        }
    }

    fn sheet(&mut self, number: u32) -> SheetId {
        let id = SheetId::generate();
        self.model.put(Object::Sheet(Sheet {
            id,
            rev: 1,
            number,
            title: format!("Sheet {number}"),
            function: None,
            width_mm: A3_WIDTH,
            height_mm: A3_HEIGHT,
            columns: DEFAULT_COLUMNS,
        }));
        id
    }

    fn device(&mut self, tag: &str, pins: &[&str]) -> DeviceId {
        let id = DeviceId::generate();
        self.model.put(Object::Device(Device {
            id,
            rev: 1,
            tag: tag.into(),
            placement: Placement::default(),
            article: None,
            description: String::new(),
            attributes: Default::default(),
        }));
        for name in pins {
            self.model.put(Object::Pin(Pin {
                id: PinId::generate(),
                rev: 1,
                owner: PinOwner::Device(id),
                name: (*name).into(),
            }));
        }
        id
    }

    fn pin(&self, device: DeviceId, name: &str) -> PinId {
        self.model
            .pins_of(PinOwner::Device(device))
            .find(|p| p.name == name)
            .unwrap()
            .id
    }

    /// Places a symbol the way the editor does: plan pins, create missing ones.
    fn place(
        &mut self,
        sheet: SheetId,
        device: DeviceId,
        symbol: &str,
        x: f32,
        y: f32,
    ) -> SymbolInstanceId {
        let sym = ec_symbol::get(symbol).unwrap();
        let plan = plan_pins(&self.model, device, sym);
        let mut pins = plan.pins.clone();
        for (index, name) in plan.new_pins {
            let id = PinId::generate();
            self.model.put(Object::Pin(Pin {
                id,
                rev: 1,
                owner: PinOwner::Device(device),
                name,
            }));
            pins[index] = Some(id);
        }
        let id = SymbolInstanceId::generate();
        let role = role_for(&self.model, device);
        self.model.put(Object::SymbolInstance(SymbolInstance {
            id,
            rev: 1,
            sheet,
            device,
            symbol: symbol.into(),
            x,
            y,
            rotation: 0,
            role,
            pins,
        }));
        id
    }

    fn wire(&mut self, sheet: SheetId, from: WireEnd, to: WireEnd, a: PinId, b: PinId) -> WireId {
        let connection = self
            .model
            .connections
            .values()
            .find(|c| c.touches(a) && c.touches(b))
            .map(|c| c.id)
            .unwrap_or_else(|| {
                let id = ConnectionId::generate();
                self.model.put(Object::Connection(Connection {
                    id,
                    rev: 1,
                    from: a,
                    to: b,
                    core: None,
                    cross_section_mm2: None,
                    color: None,
                    potential_name: None,
                }));
                id
            });
        let id = WireId::generate();
        let wire = Wire {
            id,
            rev: 1,
            sheet,
            connection,
            from,
            to,
            vertices: Vec::new(),
        };
        self.model
            .check_references(&Object::Wire(wire.clone()))
            .unwrap();
        self.model.put(Object::Wire(wire));
        id
    }
}

#[test]
fn rotation_moves_pins_and_their_directions() {
    let mut f = Fixture::new();
    let sheet = f.sheet(1);
    let k1 = f.device("K1", &["A1", "A2"]);
    let id = f.place(sheet, k1, "coil", 100.0, 50.0);
    let mut instance = f.model.symbol_instances[&id].clone();
    assert_eq!(
        pin_point(&f.model, &instance, 0),
        Some((Point::new(100.0, 42.0), Direction::Up))
    );
    instance.rotation = 90;
    assert_eq!(
        pin_point(&f.model, &instance, 0),
        Some((Point::new(108.0, 50.0), Direction::Right))
    );
    let b = instance_bounds(&f.model, &instance);
    assert!(b.width() > b.height(), "a rotated coil lies horizontally");
}

#[test]
fn wires_follow_symbols_and_route_orthogonally() {
    let mut f = Fixture::new();
    let sheet = f.sheet(1);
    let k1 = f.device("K1", &["A1", "A2"]);
    let k2 = f.device("K2", &["A1", "A2"]);
    let i1 = f.place(sheet, k1, "coil", 40.0, 40.0);
    let i2 = f.place(sheet, k2, "coil", 80.0, 100.0);
    let w = f.wire(
        sheet,
        WireEnd::Pin {
            instance: i1,
            index: 1,
        },
        WireEnd::Pin {
            instance: i2,
            index: 0,
        },
        f.pin(k1, "A2"),
        f.pin(k2, "A1"),
    );
    let path = wire_path(&f.model, &f.model.wires[&w]).unwrap();
    assert_eq!(
        path,
        vec![
            Point::new(40.0, 48.0),
            Point::new(40.0, 88.0),
            Point::new(80.0, 88.0),
            Point::new(80.0, 92.0),
        ],
        "pins are entered along their exit direction"
    );

    let mut moved = f.model.symbol_instances[&i2].clone();
    moved.x = 40.0;
    f.model.put(Object::SymbolInstance(moved));
    let path = wire_path(&f.model, &f.model.wires[&w]).unwrap();
    assert_eq!(path, vec![Point::new(40.0, 48.0), Point::new(40.0, 92.0)]);
}

#[test]
fn contact_images_are_numbered_and_cross_referenced() {
    let mut f = Fixture::new();
    let s1 = f.sheet(1);
    let s2 = f.sheet(2);
    let k1 = f.device("K1", &["A1", "A2", "13", "14"]);
    let coil = f.place(s1, k1, "coil", 60.0, 60.0);
    let no1 = f.place(s1, k1, "no_contact", 230.0, 60.0);
    let nc = f.place(s2, k1, "nc_contact", 100.0, 60.0);
    let no2 = f.place(s2, k1, "no_contact", 300.0, 60.0);

    let names = |id| -> Vec<String> {
        f.model.symbol_instances[&id]
            .pins
            .iter()
            .map(|p| f.model.pins[&p.unwrap()].name.clone())
            .collect()
    };
    assert_eq!(names(coil), ["A1", "A2"]);
    assert_eq!(names(no1), ["13", "14"], "existing article pins are reused");
    assert_eq!(
        names(nc),
        ["21", "22"],
        "the next ordinal for a new contact"
    );
    assert_eq!(names(no2), ["33", "34"]);
    assert_eq!(f.model.symbol_instances[&no1].role, SymbolRole::Auxiliary);

    let main = &f.model.symbol_instances[&coil];
    let refs: Vec<String> = contact_images(&f.model, main)
        .iter()
        .map(|c| format!("{} {}", c.pins, c.location))
        .collect();
    assert_eq!(refs, ["13-14 /1.6", "21-22 /2.3", "33-34 /2.8"]);
    let aux = &f.model.symbol_instances[&nc];
    assert_eq!(main_location(&f.model, aux).unwrap().to_string(), "/1.2");

    let texts = sheet_texts(&f.model, s2);
    assert!(
        texts
            .iter()
            .any(|t| t.text == "-K1" && t.role == TextRole::Designation)
    );
    assert!(
        texts
            .iter()
            .any(|t| t.text == "/1.2" && t.role == TextRole::CrossReference)
    );
    assert!(check::run(&f.model).is_empty());
}

#[test]
fn off_sheet_wires_point_to_each_other() {
    let mut f = Fixture::new();
    let s1 = f.sheet(1);
    let s2 = f.sheet(2);
    let k1 = f.device("K1", &["A1", "A2"]);
    let s = f.device("S1", &["13", "14"]);
    let i1 = f.place(s1, k1, "coil", 60.0, 60.0);
    let i2 = f.place(s2, s, "no_contact", 350.0, 60.0);
    let (a, b) = (f.pin(k1, "A1"), f.pin(s, "14"));
    let w1 = f.wire(
        s1,
        WireEnd::Pin {
            instance: i1,
            index: 0,
        },
        WireEnd::OffSheet { x: 60.0, y: 30.0 },
        a,
        b,
    );
    assert_eq!(off_sheet_target(&f.model, &f.model.wires[&w1]), None);
    assert_eq!(check::run(&f.model).len(), 1);
    f.wire(
        s2,
        WireEnd::Pin {
            instance: i2,
            index: 1,
        },
        WireEnd::OffSheet { x: 350.0, y: 90.0 },
        a,
        b,
    );
    assert_eq!(
        off_sheet_target(&f.model, &f.model.wires[&w1])
            .unwrap()
            .to_string(),
        "/2.9"
    );
    assert!(check::run(&f.model).is_empty());
}

#[test]
fn hit_testing_prefers_pins_then_symbols_then_wires() {
    let mut f = Fixture::new();
    let sheet = f.sheet(1);
    let k1 = f.device("K1", &["A1", "A2"]);
    let k2 = f.device("K2", &["A1", "A2"]);
    let i1 = f.place(sheet, k1, "coil", 40.0, 40.0);
    let i2 = f.place(sheet, k2, "coil", 40.0, 100.0);
    let w = f.wire(
        sheet,
        WireEnd::Pin {
            instance: i1,
            index: 1,
        },
        WireEnd::Pin {
            instance: i2,
            index: 0,
        },
        f.pin(k1, "A2"),
        f.pin(k2, "A1"),
    );
    let hit = |x, y| hit_test(&f.model, sheet, Point::new(x, y), 1.0);
    assert_eq!(
        hit(40.2, 48.3),
        Some(Hit::Pin {
            instance: i1,
            index: 1
        })
    );
    assert_eq!(hit(43.0, 40.0), Some(Hit::Instance(i1)));
    assert_eq!(hit(40.3, 70.0), Some(Hit::Wire(w)));
    assert_eq!(hit(200.0, 200.0), None);
}

#[test]
fn columns_and_snapping() {
    let mut f = Fixture::new();
    let sheet = f.sheet(3);
    let s = &f.model.sheets[&sheet];
    assert_eq!(column(s, 0.0), 1);
    assert_eq!(column(s, 41.9), 1);
    assert_eq!(column(s, 42.0), 2);
    assert_eq!(column(s, 1000.0), 10);
    assert_eq!(snap(Point::new(5.9, -2.1)), Point::new(4.0, -4.0));
    assert_eq!(frame(&f.model, s).texts.len(), 12);
}

#[test]
fn dragging_a_segment_keeps_the_route_orthogonal_and_the_ends_fixed() {
    let p = Point::new;
    let path = [p(0.0, 0.0), p(0.0, 20.0), p(40.0, 20.0), p(40.0, 30.0)];
    let v = drag_segment(&path, 1, p(3.0, 8.0)).unwrap();
    assert_eq!(v, vec![[0.0, 28.0], [40.0, 28.0]]);
    let first = drag_segment(&path, 0, p(-8.0, 0.0)).unwrap();
    assert_eq!(first, vec![[-8.0, 0.0], [-8.0, 20.0], [40.0, 20.0]]);
    assert_eq!(drag_segment(&path, 3, p(1.0, 1.0)), None);
    assert_eq!(segment_at(&path, p(20.0, 20.5), 1.0), Some(1));
}

#[test]
fn explicit_routes_follow_moved_symbols_orthogonally() {
    let mut f = Fixture::new();
    let sheet = f.sheet(1);
    let k1 = f.device("K1", &["A1", "A2"]);
    let k2 = f.device("K2", &["A1", "A2"]);
    let i1 = f.place(sheet, k1, "coil", 40.0, 40.0);
    let i2 = f.place(sheet, k2, "coil", 80.0, 100.0);
    let w = f.wire(
        sheet,
        WireEnd::Pin {
            instance: i1,
            index: 1,
        },
        WireEnd::Pin {
            instance: i2,
            index: 0,
        },
        f.pin(k1, "A2"),
        f.pin(k2, "A1"),
    );
    let mut wire = f.model.wires[&w].clone();
    wire.vertices = vec![[40.0, 60.0], [80.0, 60.0]];
    f.model.put(Object::Wire(wire));
    let mut moved = f.model.symbol_instances[&i1].clone();
    moved.x = 20.0;
    f.model.put(Object::SymbolInstance(moved));
    let path = wire_path(&f.model, &f.model.wires[&w]).unwrap();
    assert!(
        path.windows(2)
            .all(|s| s[0].x == s[1].x || s[0].y == s[1].y),
        "{path:?}"
    );
    assert_eq!(path.first().copied(), Some(Point::new(20.0, 48.0)));
}

#[test]
fn undrawn_connections_are_reported() {
    let mut f = Fixture::new();
    let sheet = f.sheet(1);
    let k1 = f.device("K1", &["A1", "A2"]);
    let k2 = f.device("K2", &["A1", "A2"]);
    let i1 = f.place(sheet, k1, "coil", 40.0, 40.0);
    f.place(sheet, k2, "coil", 80.0, 40.0);
    let (a, b) = (f.pin(k1, "A1"), f.pin(k2, "A1"));
    let connection = ConnectionId::generate();
    f.model.put(Object::Connection(Connection {
        id: connection,
        rev: 1,
        from: a,
        to: b,
        core: None,
        cross_section_mm2: None,
        color: None,
        potential_name: None,
    }));
    let undrawn = undrawn_connections(&f.model);
    assert_eq!(undrawn.len(), 1);
    assert_eq!(undrawn[0].from, (i1, 0));
    let issues = check::run(&f.model);
    assert!(matches!(
        &issues[..],
        [SchematicIssue::ConnectionNotDrawn { instance, .. }] if *instance == i1
    ));
}

#[test]
fn project_symbols_override_built_in_ones() {
    let mut f = Fixture::new();
    let sheet = f.sheet(1);
    let k1 = f.device("K1", &["A1", "A2"]);
    let i = f.place(sheet, k1, "coil", 40.0, 40.0);
    let mut coil = ec_symbol::get("coil").unwrap().clone();
    coil.pins[0].position = Point::new(0.0, -12.0);
    f.model.put(Object::SymbolDef(SymbolDef {
        id: SymbolDefId::generate(),
        rev: 1,
        symbol: coil,
    }));
    let instance = &f.model.symbol_instances[&i];
    assert_eq!(
        pin_point(&f.model, instance, 0).unwrap().0,
        Point::new(40.0, 28.0)
    );
}
