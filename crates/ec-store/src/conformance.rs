//! Conformance test suite every [`Store`] implementation must pass.
//!
//! Each check panics on failure. Call [`run_all`] from the implementation's
//! tests with a factory that returns a fresh, empty store.

use ec_command::{Command, History, PinRef, Session, UnitOfWork};
use ec_model::{
    Aspect, AttrType, AttrValue, CableId, CableTypeId, ConnectionId, DeviceId, Model, NodeId,
    ObjectKind, ObjectRef, PinId, PinOwner, Placement, Project, ProjectId, SheetId, StripId,
    SymbolDefId, SymbolInstanceId, WireId,
};

use crate::{Store, StoreError, UserRecord};

pub fn run_all<S: Store>(make: impl Fn() -> S) {
    projects_roundtrip(make());
    every_object_kind_roundtrips(make());
    updates_and_deletes_roundtrip(make());
    history_is_persisted(make());
    concurrent_modification_is_rejected_atomically(make());
    projects_are_isolated(make());
    import_round_trips(make());
    users_roundtrip(make());
}

pub fn users_roundtrip<S: Store>(mut store: S) {
    assert!(store.users().unwrap().is_empty());
    let user = |name: &str, role: &str| UserRecord {
        name: name.into(),
        password_hash: format!("hash-of-{name}"),
        role: role.into(),
    };
    store.put_user(&user("zoe", "viewer")).unwrap();
    store.put_user(&user("anna", "editor")).unwrap();
    store.put_user(&user("Anna", "viewer")).unwrap();
    let mut changed = user("anna", "admin");
    changed.password_hash = "new-hash".into();
    store.put_user(&changed).unwrap();
    assert_eq!(
        store.users().unwrap(),
        [user("Anna", "viewer"), changed, user("zoe", "viewer")]
    );
    assert!(store.delete_user("zoe").unwrap());
    assert!(!store.delete_user("zoe").unwrap());
    assert_eq!(store.users().unwrap().len(), 2);
}

fn new_project(code: &str) -> Project {
    Project {
        id: ProjectId::generate(),
        rev: 1,
        code: code.to_owned(),
        name: format!("Project {code}"),
    }
}

fn open<S: Store>(store: &mut S, code: &str) -> Session {
    let project = new_project(code);
    store.create_project(&project).expect("create project");
    let (model, history) = store.load(project.id).expect("load new project");
    assert_eq!(model, Model::new(project), "new project must be empty");
    assert_eq!(history, History::default());
    Session::new(model, history)
}

fn exec<S: Store>(store: &mut S, session: &mut Session, command: Command) {
    let work = session.execute(command).expect("execute");
    let project = session.model().project.id;
    store.commit(project, &work).expect("commit");
}

/// Something that persists the units of work produced while populating.
trait Sink {
    fn commit(&mut self, project: ProjectId, work: &UnitOfWork);
}

impl<S: Store> Sink for S {
    fn commit(&mut self, project: ProjectId, work: &UnitOfWork) {
        Store::commit(self, project, work).expect("commit");
    }
}

/// Discards units of work (for building models in memory).
struct Discard;

impl Sink for Discard {
    fn commit(&mut self, _: ProjectId, _: &UnitOfWork) {}
}

fn assert_reloads<S: Store>(store: &S, session: &Session) {
    let (model, history) = store.load(session.model().project.id).expect("reload");
    assert_eq!(&model, session.model(), "reloaded model differs");
    assert_eq!(&history, session.history(), "reloaded history differs");
}

struct Sample {
    device: DeviceId,
    strip: StripId,
    cable: CableId,
    connection: ConnectionId,
}

/// Creates at least one object of every kind.
fn populate(sink: &mut dyn Sink, session: &mut Session) -> Sample {
    let exec = |sink: &mut dyn Sink, session: &mut Session, command: Command| {
        let work = session.execute(command).expect("execute");
        sink.commit(session.model().project.id, &work);
    };
    let store = sink;
    let function = NodeId::generate();
    let location = NodeId::generate();
    let sub_location = NodeId::generate();
    exec(
        store,
        session,
        Command::CreateNode {
            id: function,
            aspect: Aspect::Function,
            code: "A1".into(),
            parent: None,
            description: "Pump control".into(),
        },
    );
    exec(
        store,
        session,
        Command::CreateNode {
            id: location,
            aspect: Aspect::Location,
            code: "L1".into(),
            parent: None,
            description: String::new(),
        },
    );
    exec(
        store,
        session,
        Command::CreateNode {
            id: sub_location,
            aspect: Aspect::Location,
            code: "C2".into(),
            parent: Some(location),
            description: "Cabinet 2".into(),
        },
    );
    let article = ec_model::ArticleId::generate();
    exec(
        store,
        session,
        Command::CreateArticle {
            id: article,
            part_number: "CT-24-1NO".into(),
            manufacturer: "ACME".into(),
            description: "Contactor 24 V".into(),
            pin_names: vec!["A1".into(), "A2".into(), "13".into(), "14".into()],
        },
    );
    exec(
        store,
        session,
        Command::DefineAttribute {
            id: ec_model::AttributeDefId::generate(),
            key: "rated_voltage".into(),
            value_type: AttrType::Real,
            unit: Some("V".into()),
            description: String::new(),
        },
    );
    let placement = Placement {
        function: Some(function),
        location: Some(sub_location),
        product: None,
    };
    let device = DeviceId::generate();
    exec(
        store,
        session,
        Command::CreateDevice {
            id: device,
            tag: "K1".into(),
            placement,
            article: Some(article),
            description: "Main contactor".into(),
        },
    );
    exec(
        store,
        session,
        Command::SetAttribute {
            device,
            key: "rated_voltage".into(),
            value: Some(AttrValue::Real(24.0)),
        },
    );
    let strip = StripId::generate();
    exec(
        store,
        session,
        Command::CreateStrip {
            id: strip,
            tag: "X1".into(),
            placement,
            description: String::new(),
        },
    );
    exec(store, session, Command::AddTerminals { strip, count: 3 });
    let terminal = session.model().terminals_of(strip)[1].id;
    exec(
        store,
        session,
        Command::SetBridge {
            terminal,
            bridge: Some(1),
        },
    );
    exec(
        store,
        session,
        Command::MoveTerminal {
            terminal,
            position: 3,
        },
    );
    exec(
        store,
        session,
        Command::RenameTerminal {
            terminal,
            name: "PE".into(),
        },
    );
    let cable_type = CableTypeId::generate();
    exec(
        store,
        session,
        Command::CreateCableType {
            id: cable_type,
            name: "3x1.5".into(),
            cross_section_mm2: Some(1.5),
            shielded: true,
            core_names: vec!["BK".into(), "BU".into(), "GNYE".into()],
        },
    );
    let cable = CableId::generate();
    exec(
        store,
        session,
        Command::CreateCable {
            id: cable,
            tag: "W1".into(),
            placement,
            cable_type: Some(cable_type),
            length_m: Some(12.5),
        },
    );
    for (cable_type, length_m) in [(None, Some(15.0)), (Some(cable_type), Some(12.5))] {
        exec(
            store,
            session,
            Command::UpdateCable {
                cable,
                cable_type,
                length_m,
            },
        );
    }
    let model = session.model();
    let from = model.pins_of(PinOwner::Device(device)).next().unwrap().id;
    let to = model
        .pins_of(PinOwner::Terminal(terminal))
        .next()
        .unwrap()
        .id;
    let core = model.cores_of(cable).next().unwrap().id;
    let connection = ConnectionId::generate();
    exec(
        store,
        session,
        Command::Connect {
            id: connection,
            from,
            to,
            core: Some(core),
            cross_section_mm2: Some(1.5),
            color: Some("BK".into()),
        },
    );
    exec(
        store,
        session,
        Command::NamePotential {
            pin: from,
            name: Some("L+".into()),
        },
    );
    let device_pins: Vec<PinId> = session
        .model()
        .pins_of(PinOwner::Device(device))
        .map(|p| p.id)
        .collect();
    let routed = ConnectionId::generate();
    exec(
        store,
        session,
        Command::Connect {
            id: routed,
            from: device_pins[2],
            to: device_pins[3],
            core: None,
            cross_section_mm2: None,
            color: None,
        },
    );
    exec(
        store,
        session,
        Command::AllocateTerminals {
            strip,
            connections: vec![routed],
        },
    );
    let sheets = [SheetId::generate(), SheetId::generate()];
    for (n, sheet) in sheets.iter().enumerate() {
        exec(
            store,
            session,
            Command::CreateSheet {
                id: *sheet,
                number: n as u32 + 1,
                title: format!("Control {n}"),
                function: Some(function),
                width_mm: 420.0,
                height_mm: 297.0,
                columns: 10,
            },
        );
    }
    let coil = SymbolInstanceId::generate();
    let contact = SymbolInstanceId::generate();
    for (id, sheet, symbol) in [
        (coil, sheets[0], "coil"),
        (contact, sheets[1], "no_contact"),
    ] {
        exec(
            store,
            session,
            Command::PlaceSymbol {
                id,
                sheet,
                device,
                symbol: symbol.into(),
                x: 100.0,
                y: 80.0,
                rotation: 90,
            },
        );
    }
    let wire = WireId::generate();
    exec(
        store,
        session,
        Command::DrawWire {
            id: wire,
            second_id: WireId::generate(),
            connection: ConnectionId::generate(),
            from: PinRef {
                instance: coil,
                index: 1,
            },
            to: PinRef {
                instance: contact,
                index: 1,
            },
        },
    );
    exec(
        store,
        session,
        Command::SetWireVertices {
            wire,
            vertices: vec![[100.0, 40.0], [140.0, 40.0]],
        },
    );
    exec(
        store,
        session,
        Command::UpdateSheet {
            sheet: sheets[1],
            number: 7,
            title: "Signals".into(),
            function: None,
        },
    );
    let mut lamp = ec_symbol::get("coil").expect("built-in coil").clone();
    lamp.name = "lamp".into();
    lamp.letter_code = "P".into();
    let symbol_def = SymbolDefId::generate();
    exec(
        store,
        session,
        Command::SaveSymbol {
            id: symbol_def,
            symbol: lamp.clone(),
        },
    );
    lamp.pins[0].name = "X1".into();
    exec(
        store,
        session,
        Command::SaveSymbol {
            id: symbol_def,
            symbol: lamp,
        },
    );
    exec(
        store,
        session,
        Command::PlaceSymbol {
            id: SymbolInstanceId::generate(),
            sheet: sheets[0],
            device,
            symbol: "lamp".into(),
            x: 200.0,
            y: 80.0,
            rotation: 0,
        },
    );
    Sample {
        device,
        strip,
        cable,
        connection,
    }
}

pub fn projects_roundtrip<S: Store>(mut store: S) {
    let b = new_project("P-B");
    let a = new_project("P-A");
    store.create_project(&b).unwrap();
    store.create_project(&a).unwrap();
    assert_eq!(store.projects().unwrap(), vec![a.clone(), b.clone()]);
    assert_eq!(store.project_by_code("P-B").unwrap(), b);

    let duplicate = new_project("P-A");
    assert!(matches!(
        store.create_project(&duplicate),
        Err(StoreError::DuplicateProject(code)) if code == "P-A"
    ));
    assert!(matches!(
        store.load(ProjectId::generate()),
        Err(StoreError::ProjectNotFound(_))
    ));
}

pub fn every_object_kind_roundtrips<S: Store>(mut store: S) {
    let mut session = open(&mut store, "P1");
    populate(&mut store as &mut dyn Sink, &mut session);
    let model = session.model();
    for kind in ObjectKind::ALL {
        assert!(
            model.objects().iter().any(|o| o.kind() == kind),
            "sample lacks {kind:?}"
        );
    }
    assert_reloads(&store, &session);
}

pub fn updates_and_deletes_roundtrip<S: Store>(mut store: S) {
    let mut session = open(&mut store, "P1");
    let sample = populate(&mut store as &mut dyn Sink, &mut session);
    exec(
        &mut store,
        &mut session,
        Command::RenameDevice {
            device: sample.device,
            tag: "K10".into(),
        },
    );
    exec(
        &mut store,
        &mut session,
        Command::AssignCore {
            connection: sample.connection,
            core: None,
        },
    );
    exec(
        &mut store,
        &mut session,
        Command::RenumberTerminals {
            strip: sample.strip,
            start: 11,
        },
    );
    assert_reloads(&store, &session);

    for target in [
        ObjectRef::new(ObjectKind::Cable, sample.cable.as_uuid()),
        ObjectRef::new(ObjectKind::Device, sample.device.as_uuid()),
        ObjectRef::new(ObjectKind::Strip, sample.strip.as_uuid()),
    ] {
        exec(&mut store, &mut session, Command::Delete { target });
        assert_reloads(&store, &session);
    }
    assert!(session.model().pins.is_empty());
    assert!(session.model().connections.is_empty());
}

pub fn history_is_persisted<S: Store>(mut store: S) {
    let mut session = open(&mut store, "P1");
    populate(&mut store as &mut dyn Sink, &mut session);
    let project = session.model().project.id;
    for _ in 0..3 {
        let work = session.undo().unwrap();
        store.commit(project, &work).unwrap();
    }
    assert_eq!(session.history().undone.len(), 3);
    assert_reloads(&store, &session);

    let work = session.redo().unwrap();
    store.commit(project, &work).unwrap();
    assert_reloads(&store, &session);

    // Reopen from storage and continue: redo the next entry, then branch off.
    let (model, history) = store.load(project).unwrap();
    let mut session = Session::new(model, history);
    let work = session.redo().unwrap();
    store.commit(project, &work).unwrap();
    exec(
        &mut store,
        &mut session,
        Command::CreateNode {
            id: NodeId::generate(),
            aspect: Aspect::Product,
            code: "P9".into(),
            parent: None,
            description: String::new(),
        },
    );
    assert!(session.history().undone.is_empty());
    assert_reloads(&store, &session);
}

pub fn concurrent_modification_is_rejected_atomically<S: Store>(mut store: S) {
    let mut first = open(&mut store, "P1");
    let sample = populate(&mut store as &mut dyn Sink, &mut first);
    let project = first.model().project.id;
    let (model, history) = store.load(project).unwrap();
    let mut second = Session::new(model, history);

    exec(
        &mut store,
        &mut first,
        Command::RenameDevice {
            device: sample.device,
            tag: "K2".into(),
        },
    );

    // Deleting the device first deletes its (unchanged) pins and connection,
    // then the device itself, whose stored revision has moved on.
    let work = second
        .execute(Command::Delete {
            target: ObjectRef::new(ObjectKind::Device, sample.device.as_uuid()),
        })
        .unwrap();
    assert!(work.changes.len() > 1);
    assert!(matches!(
        store.commit(project, &work),
        Err(StoreError::Conflict { .. })
    ));
    assert_reloads(&store, &first);
}

pub fn import_round_trips<S: Store>(mut store: S) {
    let project = new_project("IMPORTED");
    let mut session = Session::new(Model::new(project), History::default());
    populate(&mut Discard, &mut session);
    store.import(session.model()).expect("import");
    let (model, history) = store.load(session.model().project.id).unwrap();
    assert_eq!(&model, session.model(), "imported model differs");
    assert_eq!(history, History::default(), "imports are not journaled");
    assert!(matches!(
        store.import(session.model()),
        Err(StoreError::DuplicateProject(_))
    ));
}

pub fn projects_are_isolated<S: Store>(mut store: S) {
    let mut one = open(&mut store, "P1");
    populate(&mut store as &mut dyn Sink, &mut one);
    let two = open(&mut store, "P2");
    assert_reloads(&store, &two);
    assert_reloads(&store, &one);
}
