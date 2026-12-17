use ec_core::Error;
use ec_model::*;

use crate::edit::{Edit, apply};

fn potential_count(model: &Model) -> usize {
    ec_rules::potential::compute(model).len()
}
use crate::{Change, Command, History, JournalOp, Session};

fn session() -> Session {
    Session::new(
        Model::new(Project {
            id: ProjectId::generate(),
            rev: 1,
            code: "T".into(),
            name: "Test".into(),
        }),
        History::default(),
    )
}

fn create_article(s: &mut Session, pins: &[&str]) -> ArticleId {
    let id = ArticleId::generate();
    s.execute(Command::CreateArticle {
        id,
        part_number: "PN-1".into(),
        manufacturer: String::new(),
        description: String::new(),
        pin_names: pins.iter().map(|p| p.to_string()).collect(),
    })
    .unwrap();
    id
}

fn create_device(s: &mut Session, tag: &str, article: Option<ArticleId>) -> DeviceId {
    let id = DeviceId::generate();
    s.execute(Command::CreateDevice {
        id,
        tag: tag.into(),
        placement: Placement::default(),
        article,
        description: String::new(),
    })
    .unwrap();
    id
}

fn pin(s: &Session, device: DeviceId, name: &str) -> PinId {
    s.model()
        .pins_of(PinOwner::Device(device))
        .find(|p| p.name == name)
        .unwrap()
        .id
}

fn connect(s: &mut Session, from: (DeviceId, &str), to: (DeviceId, &str)) -> ConnectionId {
    let id = ConnectionId::generate();
    let (from, to) = (pin(s, from.0, from.1), pin(s, to.0, to.1));
    s.execute(Command::Connect {
        id,
        from,
        to,
        core: None,
        cross_section_mm2: None,
        color: None,
    })
    .unwrap();
    id
}

#[test]
fn device_pins_come_from_the_article_and_undo_redo_restores_them() {
    let mut s = session();
    let article = create_article(&mut s, &["A1", "A2"]);
    let device = create_device(&mut s, "K1", Some(article));
    let after_create = s.model().clone();
    assert_eq!(s.model().pins_of(PinOwner::Device(device)).count(), 2);

    let work = s.undo().unwrap();
    assert_eq!(work.journal, JournalOp::Undo);
    assert!(s.model().devices.is_empty());
    assert!(s.model().pins.is_empty());

    s.redo().unwrap();
    let mut restored = s.model().clone();
    // Revisions continue to count up; the content is identical.
    for d in restored.devices.values_mut() {
        d.rev = 1;
    }
    for p in restored.pins.values_mut() {
        p.rev = 1;
    }
    assert_eq!(restored, after_create);
}

#[test]
fn deleting_a_device_cascades_and_undo_restores_everything() {
    let mut s = session();
    let article = create_article(&mut s, &["13", "14"]);
    let k1 = create_device(&mut s, "K1", Some(article));
    let k2 = create_device(&mut s, "K2", Some(article));
    connect(&mut s, (k1, "13"), (k2, "13"));
    connect(&mut s, (k1, "13"), (k1, "14"));
    let before = s.model().clone();

    s.execute(Command::Delete {
        target: ObjectRef::new(ObjectKind::Device, k1.as_uuid()),
    })
    .unwrap();
    assert!(!s.model().devices.contains_key(&k1));
    assert!(s.model().connections.is_empty());
    assert_eq!(s.model().pins.len(), 2);

    s.undo().unwrap();
    let restored = s.model();
    assert_eq!(restored.devices.len(), before.devices.len());
    assert_eq!(
        restored.connections.keys().collect::<Vec<_>>(),
        before.connections.keys().collect::<Vec<_>>()
    );
    assert_eq!(
        restored.pins.keys().collect::<Vec<_>>(),
        before.pins.keys().collect::<Vec<_>>()
    );
}

#[test]
fn failing_edits_leave_the_model_unchanged() {
    let mut s = session();
    let device = create_device(&mut s, "K1", None);
    let mut model = s.model().clone();
    let before = model.clone();
    let mut renamed = model.devices[&device].clone();
    renamed.tag = "K9".into();
    let dangling = Pin {
        id: PinId::generate(),
        rev: 0,
        owner: PinOwner::Device(DeviceId::generate()),
        name: "1".into(),
    };
    let result = apply(
        &mut model,
        vec![
            Edit::Put(Object::Device(renamed)),
            Edit::Put(Object::Pin(dangling)),
        ],
    );
    assert!(matches!(
        result,
        Err(Error::NotFound { kind: "device", .. })
    ));
    assert_eq!(model, before);
}

#[test]
fn revisions_increase_with_every_change() {
    let mut s = session();
    let device = create_device(&mut s, "K1", None);
    let work = s
        .execute(Command::RenameDevice {
            device,
            tag: "K2".into(),
        })
        .unwrap();
    assert!(matches!(&work.changes[..], [Change::Put { object }] if object.rev() == 2));
    let work = s.undo().unwrap();
    assert!(matches!(&work.changes[..], [Change::Put { object }] if object.rev() == 3));
    assert_eq!(s.model().devices[&device].tag, "K1");
}

#[test]
fn designations_must_be_unique() {
    let mut s = session();
    let k1 = create_device(&mut s, "K1", None);
    create_device(&mut s, "K2", None);
    let err = s
        .execute(Command::CreateStrip {
            id: StripId::generate(),
            tag: "K1".into(),
            placement: Placement::default(),
            description: String::new(),
        })
        .unwrap_err();
    assert!(matches!(
        err,
        Error::Duplicate {
            kind: "designation",
            ..
        }
    ));
    let err = s
        .execute(Command::RenameDevice {
            device: k1,
            tag: "K2".into(),
        })
        .unwrap_err();
    assert!(matches!(err, Error::Duplicate { .. }));
    assert!(
        s.execute(Command::RenameDevice {
            device: k1,
            tag: "K1".into()
        })
        .is_ok(),
        "renaming to the own tag is allowed"
    );
}

#[test]
fn new_command_discards_redo_stack() {
    let mut s = session();
    create_device(&mut s, "K1", None);
    s.undo().unwrap();
    assert_eq!(s.history().undone.len(), 1);
    create_device(&mut s, "K2", None);
    assert!(s.history().undone.is_empty());
    assert_eq!(s.redo().unwrap_err(), Error::NothingToRedo);
}

#[test]
fn naming_a_potential_updates_all_its_connections() {
    let mut s = session();
    let article = create_article(&mut s, &["1", "2", "3"]);
    let k1 = create_device(&mut s, "K1", Some(article));
    connect(&mut s, (k1, "1"), (k1, "2"));
    connect(&mut s, (k1, "2"), (k1, "3"));
    s.execute(Command::NamePotential {
        pin: pin(&s, k1, "3"),
        name: Some("L+".into()),
    })
    .unwrap();
    assert!(
        s.model()
            .connections
            .values()
            .all(|c| c.potential_name.as_deref() == Some("L+"))
    );

    let unwired = create_device(&mut s, "K2", Some(article));
    let err = s
        .execute(Command::NamePotential {
            pin: pin(&s, unwired, "1"),
            name: Some("N".into()),
        })
        .unwrap_err();
    assert!(matches!(
        err,
        Error::NotFound {
            kind: "potential",
            ..
        }
    ));
}

#[test]
fn a_core_carries_only_one_connection_and_deleting_the_cable_frees_it() {
    let mut s = session();
    let article = create_article(&mut s, &["1", "2", "3"]);
    let k1 = create_device(&mut s, "K1", Some(article));
    let cable_type = CableTypeId::generate();
    s.execute(Command::CreateCableType {
        id: cable_type,
        name: "2x1".into(),
        cross_section_mm2: Some(1.0),
        shielded: false,
        core_names: vec!["1".into(), "2".into()],
    })
    .unwrap();
    let cable = CableId::generate();
    s.execute(Command::CreateCable {
        id: cable,
        tag: "W1".into(),
        placement: Placement::default(),
        cable_type: Some(cable_type),
        length_m: None,
    })
    .unwrap();
    let core = s.model().cores_of(cable).next().unwrap().id;
    let first = connect(&mut s, (k1, "1"), (k1, "2"));
    s.execute(Command::AssignCore {
        connection: first,
        core: Some(core),
    })
    .unwrap();
    let second = connect(&mut s, (k1, "2"), (k1, "3"));
    let err = s
        .execute(Command::AssignCore {
            connection: second,
            core: Some(core),
        })
        .unwrap_err();
    assert!(matches!(err, Error::InUse { kind: "core", .. }));

    s.execute(Command::Delete {
        target: ObjectRef::new(ObjectKind::Cable, cable.as_uuid()),
    })
    .unwrap();
    assert!(s.model().cores.is_empty());
    assert_eq!(s.model().connections[&first].core, None);
}

#[test]
fn connection_cross_section_and_color_can_be_changed_and_undone() {
    let mut s = session();
    let article = create_article(&mut s, &["1", "2"]);
    let k1 = create_device(&mut s, "K1", Some(article));
    let c = connect(&mut s, (k1, "1"), (k1, "2"));
    s.execute(Command::UpdateConnection {
        connection: c,
        cross_section_mm2: Some(1.5),
        color: Some(" BU ".into()),
    })
    .unwrap();
    let conn = &s.model().connections[&c];
    assert_eq!(
        (conn.cross_section_mm2, conn.color.as_deref()),
        (Some(1.5), Some("BU"))
    );
    let err = s
        .execute(Command::UpdateConnection {
            connection: c,
            cross_section_mm2: Some(-1.0),
            color: None,
        })
        .unwrap_err();
    assert!(matches!(err, Error::InvalidValue { .. }));
    s.undo().unwrap();
    let conn = &s.model().connections[&c];
    assert_eq!(
        (conn.cross_section_mm2, conn.color.as_deref()),
        (None, None)
    );
}

#[test]
fn referenced_structure_nodes_cannot_be_deleted() {
    let mut s = session();
    let node = NodeId::generate();
    s.execute(Command::CreateNode {
        id: node,
        aspect: Aspect::Function,
        code: "A1".into(),
        parent: None,
        description: String::new(),
    })
    .unwrap();
    s.execute(Command::CreateDevice {
        id: DeviceId::generate(),
        tag: "K1".into(),
        placement: Placement {
            function: Some(node),
            ..Placement::default()
        },
        article: None,
        description: String::new(),
    })
    .unwrap();
    let err = s
        .execute(Command::Delete {
            target: ObjectRef::new(ObjectKind::Node, node.as_uuid()),
        })
        .unwrap_err();
    assert!(matches!(err, Error::InUse { kind: "node", .. }));
}

#[test]
fn terminals_get_two_pins_and_renumbering_keeps_order() {
    let mut s = session();
    let strip = StripId::generate();
    s.execute(Command::CreateStrip {
        id: strip,
        tag: "X1".into(),
        placement: Placement::default(),
        description: String::new(),
    })
    .unwrap();
    s.execute(Command::AddTerminals { strip, count: 3 })
        .unwrap();
    assert_eq!(s.model().pins.len(), 6);
    s.execute(Command::RenumberTerminals { strip, start: 10 })
        .unwrap();
    let names: Vec<_> = s
        .model()
        .terminals_of(strip)
        .iter()
        .map(|t| t.name.clone())
        .collect();
    assert_eq!(names, ["10", "11", "12"]);
    assert!(matches!(
        s.execute(Command::AddTerminals { strip, count: 0 }),
        Err(Error::InvalidValue { field: "count", .. })
    ));
}

#[test]
fn attribute_values_must_match_their_definition() {
    let mut s = session();
    s.execute(Command::DefineAttribute {
        id: AttributeDefId::generate(),
        key: "voltage".into(),
        value_type: AttrType::Real,
        unit: Some("V".into()),
        description: String::new(),
    })
    .unwrap();
    let device = create_device(&mut s, "K1", None);
    let err = s
        .execute(Command::SetAttribute {
            device,
            key: "voltage".into(),
            value: Some(AttrValue::Text("high".into())),
        })
        .unwrap_err();
    assert!(matches!(err, Error::TypeMismatch { .. }));
    let err = s
        .execute(Command::SetAttribute {
            device,
            key: "undefined".into(),
            value: Some(AttrValue::Integer(1)),
        })
        .unwrap_err();
    assert!(matches!(
        err,
        Error::NotFound {
            kind: "attribute",
            ..
        }
    ));
    s.execute(Command::SetAttribute {
        device,
        key: "voltage".into(),
        value: Some(AttrValue::Real(24.0)),
    })
    .unwrap();
}

#[test]
fn device_description_can_be_changed_and_undone() {
    let mut s = session();
    let device = create_device(&mut s, "K1", None);
    s.execute(Command::SetDeviceDescription {
        device,
        description: "主接触器".into(),
    })
    .unwrap();
    assert_eq!(s.model().devices[&device].description, "主接触器");
    s.undo().unwrap();
    assert_eq!(s.model().devices[&device].description, "");
}

fn strip_with_terminals(s: &mut Session, count: u32) -> (StripId, Vec<TerminalId>) {
    let strip = StripId::generate();
    s.execute(Command::CreateStrip {
        id: strip,
        tag: "X1".into(),
        placement: Placement::default(),
        description: String::new(),
    })
    .unwrap();
    s.execute(Command::AddTerminals { strip, count }).unwrap();
    let terminals = s.model().terminals_of(strip).iter().map(|t| t.id).collect();
    (strip, terminals)
}

#[test]
fn terminals_can_be_renamed_and_reordered() {
    let mut s = session();
    let (strip, t) = strip_with_terminals(&mut s, 4);
    let names = |s: &Session| -> Vec<String> {
        s.model()
            .terminals_of(strip)
            .iter()
            .map(|t| t.name.clone())
            .collect()
    };

    s.execute(Command::RenameTerminal {
        terminal: t[0],
        name: "PE".into(),
    })
    .unwrap();
    assert!(matches!(
        s.execute(Command::RenameTerminal {
            terminal: t[1],
            name: "PE".into(),
        }),
        Err(Error::Duplicate { .. })
    ));

    s.execute(Command::MoveTerminal {
        terminal: t[3],
        position: 1,
    })
    .unwrap();
    assert_eq!(names(&s), ["4", "PE", "2", "3"]);
    let positions: Vec<u32> = s
        .model()
        .terminals_of(strip)
        .iter()
        .map(|t| t.position)
        .collect();
    assert_eq!(positions, [1, 2, 3, 4]);
    assert!(matches!(
        s.execute(Command::MoveTerminal {
            terminal: t[0],
            position: 5,
        }),
        Err(Error::InvalidValue { .. })
    ));

    s.undo().unwrap();
    assert_eq!(names(&s), ["PE", "2", "3", "4"]);
}

#[test]
fn cable_type_change_replaces_free_cores_only() {
    let mut s = session();
    let mut types = Vec::new();
    for (name, cores) in [("2x1", vec!["1", "2"]), ("3x1", vec!["1", "2", "PE"])] {
        let id = CableTypeId::generate();
        s.execute(Command::CreateCableType {
            id,
            name: name.into(),
            cross_section_mm2: Some(1.0),
            shielded: false,
            core_names: cores.into_iter().map(String::from).collect(),
        })
        .unwrap();
        types.push(id);
    }
    let cable = CableId::generate();
    s.execute(Command::CreateCable {
        id: cable,
        tag: "W1".into(),
        placement: Placement::default(),
        cable_type: Some(types[0]),
        length_m: None,
    })
    .unwrap();
    let core_names = |s: &Session| -> Vec<String> {
        let mut names: Vec<String> = s.model().cores_of(cable).map(|c| c.name.clone()).collect();
        names.sort();
        names
    };

    s.execute(Command::UpdateCable {
        cable,
        cable_type: Some(types[1]),
        length_m: Some(7.5),
    })
    .unwrap();
    assert_eq!(core_names(&s), ["1", "2", "PE"]);
    assert_eq!(s.model().cables[&cable].length_m, Some(7.5));

    let article = create_article(&mut s, &["1", "2"]);
    let a = create_device(&mut s, "K1", Some(article));
    let connection = connect(&mut s, (a, "1"), (a, "2"));
    let core = s.model().cores_of(cable).next().unwrap().id;
    s.execute(Command::AssignCore {
        connection,
        core: Some(core),
    })
    .unwrap();
    assert!(matches!(
        s.execute(Command::UpdateCable {
            cable,
            cable_type: Some(types[0]),
            length_m: None,
        }),
        Err(Error::InUse { .. })
    ));
    s.execute(Command::UpdateCable {
        cable,
        cable_type: Some(types[1]),
        length_m: Some(9.0),
    })
    .unwrap();
    assert_eq!(s.model().connections[&connection].core, Some(core));

    for _ in 0..6 {
        s.undo().unwrap();
    }
    assert_eq!(core_names(&s), ["1", "2"]);
    assert_eq!(s.model().cables[&cable].length_m, None);
}

#[test]
fn allocation_splits_connections_at_free_terminals() {
    let mut s = session();
    let location = |s: &mut Session, code: &str| {
        let id = NodeId::generate();
        s.execute(Command::CreateNode {
            id,
            aspect: Aspect::Location,
            code: code.into(),
            parent: None,
            description: String::new(),
        })
        .unwrap();
        id
    };
    let cabinet = location(&mut s, "L1");
    let field = location(&mut s, "L2");
    let article = create_article(&mut s, &["1", "2"]);
    let device = |s: &mut Session, tag: &str, at: NodeId| {
        let id = DeviceId::generate();
        s.execute(Command::CreateDevice {
            id,
            tag: tag.into(),
            placement: Placement {
                location: Some(at),
                ..Placement::default()
            },
            article: Some(article),
            description: String::new(),
        })
        .unwrap();
        id
    };
    let k1 = device(&mut s, "K1", cabinet);
    let m1 = device(&mut s, "M1", field);
    let strip = StripId::generate();
    s.execute(Command::CreateStrip {
        id: strip,
        tag: "X1".into(),
        placement: Placement {
            location: Some(cabinet),
            ..Placement::default()
        },
        description: String::new(),
    })
    .unwrap();
    s.execute(Command::AddTerminals { strip, count: 1 })
        .unwrap();
    let first = connect(&mut s, (k1, "1"), (m1, "1"));
    let second = connect(&mut s, (m1, "2"), (k1, "2"));
    let before = potential_count(s.model());

    s.execute(Command::AllocateTerminals {
        strip,
        connections: vec![first, second],
    })
    .unwrap();
    let model = s.model();
    let terminals = model.terminals_of(strip);
    assert_eq!(terminals.len(), 2, "one terminal was added");
    assert_eq!(model.connections.len(), 4);
    let terminal_pin = |t: usize, name: &str| {
        model
            .pins_of(PinOwner::Terminal(terminals[t].id))
            .find(|p| p.name == name)
            .unwrap()
            .id
    };
    let field_side = &model.connections[&first];
    assert_eq!(field_side.from, pin(&s, m1, "1"));
    assert_eq!(field_side.to, terminal_pin(0, "1"));
    assert_eq!(model.connections[&second].to, terminal_pin(1, "1"));
    assert!(
        model
            .connections_of(terminal_pin(0, "2"))
            .any(|c| c.touches(pin(&s, k1, "1")))
    );
    assert_eq!(potential_count(model), before);

    assert!(matches!(
        s.execute(Command::AllocateTerminals {
            strip,
            connections: vec![first],
        }),
        Err(Error::InvalidValue { .. })
    ));
    s.undo().unwrap();
    assert_eq!(s.model().connections.len(), 2);
    assert_eq!(s.model().terminals_of(strip).len(), 1);
}

#[test]
fn revert_applies_inverse_edits_only_on_unchanged_objects() {
    use crate::{Expect, JournalOp};
    let mut s = session();
    let k1 = create_device(&mut s, "K1", None);
    let k2 = create_device(&mut s, "K2", None);
    let rename = |s: &mut Session, device, tag: &str| {
        let work = s
            .execute(Command::RenameDevice {
                device,
                tag: tag.into(),
            })
            .unwrap();
        let JournalOp::Push(entry) = work.journal else {
            panic!("expected a new entry")
        };
        (Expect::after(&work.changes), entry.undo)
    };

    let (expect, undo) = rename(&mut s, k1, "K10");
    rename(&mut s, k2, "K20");
    s.execute(Command::Revert {
        expect: expect.clone(),
        edits: undo.clone(),
    })
    .unwrap();
    assert_eq!(s.model().devices[&k1].tag, "K1");
    assert_eq!(s.model().devices[&k2].tag, "K20");
    assert!(matches!(
        s.execute(Command::Revert {
            expect,
            edits: undo
        }),
        Err(Error::Stale { .. })
    ));

    let (expect, undo) = rename(&mut s, k2, "K21");
    rename(&mut s, k2, "K22");
    let err = s
        .execute(Command::Revert {
            expect,
            edits: undo,
        })
        .unwrap_err();
    assert_eq!(
        err,
        Error::Stale {
            kind: "device",
            id: "-K22".into()
        }
    );
}

#[test]
fn failed_checks_leave_model_and_history_unchanged() {
    let mut s = session();
    let k1 = create_device(&mut s, "K1", None);
    let before = s.model().clone();
    let entries = s.history().done.len();
    let err = s
        .execute_checked(
            Command::RenameDevice {
                device: k1,
                tag: "K9".into(),
            },
            |model, changes, _| {
                assert_eq!(model.devices[&k1].tag, "K9");
                assert_eq!(changes.len(), 1);
                Err(Error::Locked {
                    kind: "device",
                    id: "-K1".into(),
                    user: "anna".into(),
                })
            },
        )
        .unwrap_err();
    assert!(matches!(err, Error::Locked { .. }));
    assert_eq!(s.model(), &before);
    assert_eq!(s.history().done.len(), entries);
}

mod schematic {
    use super::*;
    use crate::PinRef;

    fn sheet(s: &mut Session, number: u32) -> SheetId {
        let id = SheetId::generate();
        s.execute(Command::CreateSheet {
            id,
            number,
            title: String::new(),
            function: None,
            width_mm: 420.0,
            height_mm: 297.0,
            columns: 10,
        })
        .unwrap();
        id
    }

    fn place(
        s: &mut Session,
        sheet: SheetId,
        device: DeviceId,
        symbol: &str,
        x: f32,
    ) -> SymbolInstanceId {
        let id = SymbolInstanceId::generate();
        s.execute(Command::PlaceSymbol {
            id,
            sheet,
            device,
            symbol: symbol.into(),
            x,
            y: 60.0,
            rotation: 0,
        })
        .unwrap();
        id
    }

    fn wire(s: &mut Session, a: SymbolInstanceId, ai: u32, b: SymbolInstanceId, bi: u32) -> WireId {
        let id = WireId::generate();
        s.execute(Command::DrawWire {
            id,
            second_id: WireId::generate(),
            connection: ConnectionId::generate(),
            from: PinRef {
                instance: a,
                index: ai,
            },
            to: PinRef {
                instance: b,
                index: bi,
            },
        })
        .unwrap();
        id
    }

    /// Two coils on one sheet joined by a wire, plus a contact image of K1.
    fn setup() -> (
        Session,
        SheetId,
        DeviceId,
        DeviceId,
        SymbolInstanceId,
        SymbolInstanceId,
        WireId,
    ) {
        let mut s = session();
        let sh = sheet(&mut s, 1);
        let k1 = create_device(&mut s, "K1", None);
        let k2 = create_device(&mut s, "K2", None);
        let c1 = place(&mut s, sh, k1, "coil", 40.0);
        let c2 = place(&mut s, sh, k2, "coil", 80.0);
        place(&mut s, sh, k1, "no_contact", 200.0);
        let w = wire(&mut s, c1, 1, c2, 1);
        (s, sh, k1, k2, c1, c2, w)
    }

    #[test]
    fn placing_creates_pins_and_drawing_creates_the_connection() {
        let (s, _, k1, k2, c1, _, w) = setup();
        let m = s.model();
        let names: Vec<_> = m
            .pins_of(PinOwner::Device(k1))
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(names, ["A1", "A2", "13", "14"]);
        assert_eq!(m.symbol_instances[&c1].role, SymbolRole::Main);
        let c = &m.connections[&m.wires[&w].connection];
        assert!(c.touches(pin(&s, k1, "A2")) && c.touches(pin(&s, k2, "A2")));
        assert!(ec_rules::potential::of_pin(m, pin(&s, k1, "A2")).is_some());
    }

    #[test]
    fn a_connection_is_drawn_only_once_per_symbol() {
        let (mut s, _, _, _, c1, c2, _) = setup();
        let err = s
            .execute(Command::DrawWire {
                id: WireId::generate(),
                second_id: WireId::generate(),
                connection: ConnectionId::generate(),
                from: PinRef {
                    instance: c2,
                    index: 1,
                },
                to: PinRef {
                    instance: c1,
                    index: 1,
                },
            })
            .unwrap_err();
        assert!(matches!(err, Error::Duplicate { kind: "wire", .. }));
    }

    #[test]
    fn wires_across_sheets_become_off_sheet_pairs() {
        let mut s = session();
        let s1 = sheet(&mut s, 1);
        let s2 = sheet(&mut s, 2);
        let k1 = create_device(&mut s, "K1", None);
        let k2 = create_device(&mut s, "K2", None);
        let a = place(&mut s, s1, k1, "coil", 40.0);
        let b = place(&mut s, s2, k2, "coil", 300.0);
        let w = wire(&mut s, a, 0, b, 0);
        let m = s.model();
        assert_eq!(m.wires.len(), 2);
        assert_eq!(m.connections.len(), 1);
        let target = ec_schematic::off_sheet_target(m, &m.wires[&w]).unwrap();
        assert_eq!(target.to_string(), "/2.8");
        assert!(ec_schematic::check::run(m).is_empty());

        s.execute(Command::RotateSymbol {
            instance: a,
            rotation: 90,
        })
        .unwrap();
        let m = s.model();
        let path = ec_schematic::wire_path(m, &m.wires[&w]).unwrap();
        let (pin, _) = ec_schematic::pin_point(m, &m.symbol_instances[&a], 0).unwrap();
        assert_eq!(path.first().copied(), Some(pin));
        assert_eq!(
            path.last().copied(),
            Some(ec_schematic::Point::new(pin.x + 12.0, pin.y)),
            "the off-sheet stub follows the rotated pin"
        );
    }

    #[test]
    fn deleting_graphics_keeps_engineering_data() {
        let (mut s, _, k1, _, c1, _, w) = setup();
        let connection = s.model().wires[&w].connection;
        let before = s.model().clone();
        s.execute(Command::Delete {
            target: ObjectRef::new(ObjectKind::SymbolInstance, c1.as_uuid()),
        })
        .unwrap();
        let m = s.model();
        assert!(m.wires.is_empty());
        assert!(m.devices.contains_key(&k1));
        assert!(m.connections.contains_key(&connection));
        s.undo().unwrap();
        assert_eq!(
            s.model().wires.keys().collect::<Vec<_>>(),
            before.wires.keys().collect::<Vec<_>>()
        );
        assert_eq!(
            s.model().symbol_instances.len(),
            before.symbol_instances.len()
        );
    }

    #[test]
    fn deleting_a_device_removes_its_symbols_and_wires_and_undo_restores_them() {
        let (mut s, _, k1, _, _, _, _) = setup();
        let before = s.model().clone();
        s.execute(Command::Delete {
            target: ObjectRef::new(ObjectKind::Device, k1.as_uuid()),
        })
        .unwrap();
        let m = s.model();
        assert_eq!(m.symbol_instances.len(), 1);
        assert!(m.wires.is_empty() && m.connections.is_empty());
        s.undo().unwrap();
        let m = s.model();
        for kind in ObjectKind::ALL {
            let ids = |model: &Model| -> Vec<_> {
                model
                    .objects()
                    .iter()
                    .filter(|o| o.kind() == kind)
                    .map(|o| o.id())
                    .collect()
            };
            assert_eq!(ids(m), ids(&before), "{kind:?}");
        }
    }

    #[test]
    fn deleting_a_shown_pin_unmaps_it_and_removes_its_wire() {
        let (mut s, _, k1, _, c1, _, _) = setup();
        let a2 = pin(&s, k1, "A2");
        s.execute(Command::Delete {
            target: ObjectRef::new(ObjectKind::Pin, a2.as_uuid()),
        })
        .unwrap();
        let m = s.model();
        assert_eq!(m.symbol_instances[&c1].pins[1], None);
        assert!(m.wires.is_empty());
        s.undo().unwrap();
        assert_eq!(s.model().symbol_instances[&c1].pins[1], Some(a2));
        assert_eq!(s.model().wires.len(), 1);
    }

    #[test]
    fn deleting_a_sheet_keeps_devices() {
        let (mut s, sh, k1, k2, _, _, _) = setup();
        s.execute(Command::Delete {
            target: ObjectRef::new(ObjectKind::Sheet, sh.as_uuid()),
        })
        .unwrap();
        let m = s.model();
        assert!(m.symbol_instances.is_empty() && m.wires.is_empty() && m.sheets.is_empty());
        assert!(m.devices.contains_key(&k1) && m.devices.contains_key(&k2));
        assert_eq!(m.connections.len(), 1);
    }

    #[test]
    fn moving_keeps_wires_attached() {
        let (mut s, _, _, _, _, c2, w) = setup();
        s.execute(Command::MoveSymbol {
            instance: c2,
            x: 40.0,
            y: 120.0,
        })
        .unwrap();
        let path = ec_schematic::wire_path(s.model(), &s.model().wires[&w]).unwrap();
        assert_eq!(
            path.last().copied(),
            Some(ec_schematic::Point::new(40.0, 128.0))
        );
        s.undo().unwrap();
        assert_eq!(s.model().symbol_instances[&c2].x, 80.0);
    }

    #[test]
    fn a_batch_is_one_undo_step_and_atomic() {
        let mut s = session();
        let sh = sheet(&mut s, 1);
        let device = DeviceId::generate();
        let create = Command::CreateDevice {
            id: device,
            tag: "K7".into(),
            placement: Placement::default(),
            article: None,
            description: String::new(),
        };
        let place = Command::PlaceSymbol {
            id: SymbolInstanceId::generate(),
            sheet: sh,
            device,
            symbol: "coil".into(),
            x: 10.0,
            y: 10.0,
            rotation: 0,
        };
        let before = s.model().clone();
        let bad = Command::PlaceSymbol {
            id: SymbolInstanceId::generate(),
            sheet: sh,
            device,
            symbol: "no-such-symbol".into(),
            x: 10.0,
            y: 10.0,
            rotation: 0,
        };
        let err = s
            .execute(Command::Batch {
                commands: vec![create.clone(), bad],
            })
            .unwrap_err();
        assert!(matches!(
            err,
            Error::InvalidValue {
                field: "symbol",
                ..
            }
        ));
        assert_eq!(s.model(), &before, "a failed batch leaves no trace");

        let batch = Command::Batch {
            commands: vec![create, place],
        };
        assert_eq!(batch.label_id(), "command-place-symbol");
        s.execute(batch).unwrap();
        assert_eq!(s.model().symbol_instances.len(), 1);
        s.undo().unwrap();

        assert_eq!(s.model().devices.len(), 0);
        s.redo().unwrap();
        assert_eq!(s.model().devices.len(), 1);
        assert_eq!(s.model().symbol_instances.len(), 1);
    }

    fn lamp(pins: usize) -> ec_symbol::Symbol {
        let mut symbol = ec_symbol::get("coil").unwrap().clone();
        symbol.name = "lamp".into();
        symbol.letter_code = "P".into();
        symbol.pins.truncate(pins);
        symbol
    }

    #[test]
    fn project_symbols_are_saved_placed_and_protected_while_in_use() {
        let (mut s, sh, _, _, _, _, _) = setup();
        let id = SymbolDefId::generate();
        s.execute(Command::SaveSymbol {
            id,
            symbol: lamp(2),
        })
        .unwrap();
        let h1 = create_device(&mut s, "H1", None);
        let lamp_instance = place(&mut s, sh, h1, "lamp", 300.0);
        let names: Vec<_> = s
            .model()
            .pins_of(PinOwner::Device(h1))
            .map(|p| p.name.clone())
            .collect();
        assert_eq!(names, ["A1", "A2"]);

        let mut moved = lamp(2);
        moved.pins[0].name = "X1".into();
        s.execute(Command::SaveSymbol { id, symbol: moved })
            .unwrap();
        assert!(matches!(
            s.execute(Command::SaveSymbol {
                id,
                symbol: lamp(1)
            }),
            Err(Error::InUse {
                kind: "symbol_def",
                ..
            })
        ));
        let mut renamed = lamp(2);
        renamed.name = "lamp2".into();
        assert!(matches!(
            s.execute(Command::SaveSymbol {
                id,
                symbol: renamed
            }),
            Err(Error::InUse { .. })
        ));
        assert!(matches!(
            s.execute(Command::SaveSymbol {
                id: SymbolDefId::generate(),
                symbol: lamp(2)
            }),
            Err(Error::Duplicate {
                kind: "symbol_def",
                ..
            })
        ));
        let target = ObjectRef::new(ObjectKind::SymbolDef, id.as_uuid());
        assert!(matches!(
            s.execute(Command::Delete { target }),
            Err(Error::InUse { .. })
        ));
        s.execute(Command::Delete {
            target: ObjectRef::new(ObjectKind::SymbolInstance, lamp_instance.as_uuid()),
        })
        .unwrap();
        s.execute(Command::Delete { target }).unwrap();

        let mut bad = lamp(2);
        bad.letter_code = "p1".into();
        assert!(matches!(
            s.execute(Command::SaveSymbol { id, symbol: bad }),
            Err(Error::InvalidValue { field: "code", .. })
        ));
    }

    #[test]
    fn overriding_a_used_built_in_symbol_keeps_its_pin_count() {
        let (mut s, ..) = setup();
        let mut coil = ec_symbol::get("coil").unwrap().clone();
        coil.pins[0].position.y = -12.0;
        let id = SymbolDefId::generate();
        s.execute(Command::SaveSymbol {
            id,
            symbol: coil.clone(),
        })
        .unwrap();
        coil.pins.pop();
        assert!(s.execute(Command::SaveSymbol { id, symbol: coil }).is_err());
        s.execute(Command::Delete {
            target: ObjectRef::new(ObjectKind::SymbolDef, id.as_uuid()),
        })
        .unwrap();
    }

    #[test]
    fn sheets_can_be_renumbered_and_retitled() {
        let mut s = session();
        let a = sheet(&mut s, 1);
        sheet(&mut s, 2);
        let update = |number| Command::UpdateSheet {
            sheet: a,
            number,
            title: "Power".into(),
            function: None,
        };
        assert!(matches!(s.execute(update(2)), Err(Error::Duplicate { .. })));
        s.execute(update(5)).unwrap();
        assert_eq!(s.model().sheets[&a].number, 5);
        assert_eq!(s.model().sheets[&a].title, "Power");
        s.undo().unwrap();
        assert_eq!(s.model().sheets[&a].number, 1);
    }

    #[test]
    fn wire_routes_can_be_set_and_reset() {
        let (mut s, _, _, _, _, _, w) = setup();
        s.execute(Command::SetWireVertices {
            wire: w,
            vertices: vec![[40.0, 30.0], [80.0, 30.0]],
        })
        .unwrap();
        let path = ec_schematic::wire_path(s.model(), &s.model().wires[&w]).unwrap();
        assert!(path.contains(&ec_schematic::Point::new(80.0, 30.0)));
        assert!(
            s.execute(Command::SetWireVertices {
                wire: w,
                vertices: vec![[f32::NAN, 0.0]]
            })
            .is_err()
        );
        s.execute(Command::SetWireVertices {
            wire: w,
            vertices: Vec::new(),
        })
        .unwrap();
        assert!(s.model().wires[&w].vertices.is_empty());
    }
}
