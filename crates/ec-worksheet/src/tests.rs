use ec_command::{Command, History, Session};
use ec_core::Error;
use ec_i18n::Localizer;
use ec_model::*;

use crate::edit::replace_in;
use crate::*;

fn l() -> Localizer {
    Localizer::new("en-US", WORKSHEET_RESOURCES)
}

struct P {
    s: Session,
}

impl P {
    fn new() -> Self {
        Self {
            s: Session::new(
                Model::new(Project {
                    id: ProjectId::generate(),
                    rev: 1,
                    code: "P".into(),
                    name: "Test".into(),
                }),
                History::default(),
            ),
        }
    }

    fn run(&mut self, c: Command) {
        self.s.execute(c).unwrap();
    }

    fn model(&self) -> &Model {
        self.s.model()
    }

    fn device(&mut self, tag: &str, description: &str) -> DeviceId {
        let id = DeviceId::generate();
        self.run(Command::CreateDevice {
            id,
            tag: tag.into(),
            placement: Placement::default(),
            article: None,
            description: description.into(),
        });
        for name in ["1", "2"] {
            self.run(Command::AddPin {
                id: PinId::generate(),
                device: id,
                name: name.into(),
            });
        }
        id
    }

    fn pin(&self, device: DeviceId, name: &str) -> PinId {
        self.model()
            .pins_of(PinOwner::Device(device))
            .find(|p| p.name == name)
            .unwrap()
            .id
    }

    fn table(&self, kind: SheetKind) -> Table {
        build(self.model(), kind, &l())
    }
}

fn targets(table: &Table, rows: &[usize]) -> Vec<ObjectRef> {
    rows.iter().map(|&r| table.rows[r].target).collect()
}

fn column(table: &Table, field: &Field) -> usize {
    table.column_of(field).unwrap()
}

#[test]
fn devices_are_sorted_naturally_and_show_attributes() {
    let mut p = P::new();
    p.run(Command::DefineAttribute {
        id: AttributeDefId::generate(),
        key: "voltage".into(),
        value_type: AttrType::Integer,
        unit: Some("V".into()),
        description: String::new(),
    });
    p.device("K10", "");
    let k2 = p.device("K2", "Pump");
    p.run(Command::SetAttribute {
        device: k2,
        key: "voltage".into(),
        value: Some(AttrValue::Integer(24)),
    });
    let t = p.table(SheetKind::Devices);
    let first: Vec<&str> = t.rows.iter().map(|r| r.cells[0].as_str()).collect();
    assert_eq!(first, ["-K2", "-K10"]);
    let voltage = column(&t, &Field::Attribute("voltage".into()));
    assert_eq!(t.columns[voltage].title, "voltage (V)");
    assert_eq!(t.rows[0].cells[voltage], "24");
    assert_eq!(t.rows[0].cells[column(&t, &Field::Pins)], "2");
    assert!(t.columns[voltage].editable() && !t.columns[0].editable());
}

#[test]
fn filter_requires_every_word_and_can_be_limited_to_a_column() {
    let mut p = P::new();
    p.device("K1", "Main pump motor");
    p.device("K2", "Spare pump");
    p.device("M1", "Fan motor");
    let t = p.table(SheetKind::Devices);
    let shown = |text: &str, column| {
        let rows = t.visible(&Filter {
            text: text.into(),
            column,
        });
        rows.iter()
            .map(|&r| t.rows[r].cells[0].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(shown("", None).len(), 3);
    assert_eq!(shown("PUMP motor", None), ["-K1"]);
    assert_eq!(shown("motor", None), ["-K1", "-M1"]);
    let description = column(&t, &Field::Description);
    assert_eq!(shown("k", Some(description)), Vec::<String>::new());
    assert_eq!(shown("k", Some(0)), ["-K1", "-K2"]);
}

#[test]
fn fill_is_one_batch_that_undoes_as_a_whole() {
    let mut p = P::new();
    p.device("K1", "a");
    p.device("K2", "b");
    p.device("K3", "same");
    let t = p.table(SheetKind::Devices);
    let field = Field::Description;
    let all = targets(&t, &[0, 1, 2]);
    let command = fill(p.model(), &all, &field, "same").unwrap().unwrap();
    // Only the two changed devices are edited.
    match &command {
        Command::Batch { commands } => assert_eq!(commands.len(), 2),
        other => panic!("expected a batch, got {other:?}"),
    }
    p.run(command);
    assert!(p.model().devices.values().all(|d| d.description == "same"));
    assert_eq!(fill(p.model(), &all, &field, "same").unwrap(), None);
    p.s.undo().unwrap();
    let mut descriptions: Vec<_> = p
        .model()
        .devices
        .values()
        .map(|d| d.description.clone())
        .collect();
    descriptions.sort();
    assert_eq!(descriptions, ["a", "b", "same"]);
}

#[test]
fn an_invalid_value_rejects_the_whole_batch() {
    let mut p = P::new();
    p.device("K1", "");
    p.device("K2", "");
    let t = p.table(SheetKind::Devices);
    let all = targets(&t, &[0, 1]);
    // Renaming both devices to K9 would create a duplicate designation.
    let command = fill(p.model(), &all, &Field::Tag, "K9").unwrap().unwrap();
    let before = p.model().clone();
    assert!(matches!(p.s.execute(command), Err(Error::Duplicate { .. })));
    assert_eq!(p.model(), &before);
    assert!(matches!(
        fill(p.model(), &all, &Field::Tag, " "),
        Err(Error::InvalidValue { field: "tag", .. })
    ));
}

#[test]
fn attribute_values_are_parsed_by_type() {
    let mut p = P::new();
    p.run(Command::DefineAttribute {
        id: AttributeDefId::generate(),
        key: "voltage".into(),
        value_type: AttrType::Integer,
        unit: None,
        description: String::new(),
    });
    let k1 = p.device("K1", "");
    let target = [ObjectRef::new(ObjectKind::Device, k1.as_uuid())];
    let field = Field::Attribute("voltage".into());
    assert!(matches!(
        fill(p.model(), &target, &field, "high"),
        Err(Error::TypeMismatch {
            expected: "integer",
            ..
        })
    ));
    p.run(fill(p.model(), &target, &field, "230").unwrap().unwrap());
    assert_eq!(
        p.model().devices[&k1].attributes["voltage"],
        AttrValue::Integer(230)
    );
    p.run(fill(p.model(), &target, &field, "").unwrap().unwrap());
    assert!(p.model().devices[&k1].attributes.is_empty());
}

#[test]
fn connections_terminals_and_cables_can_be_filled() {
    let mut p = P::new();
    let k1 = p.device("K1", "");
    let k2 = p.device("K2", "");
    for (a, b) in [
        (p.pin(k1, "1"), p.pin(k2, "1")),
        (p.pin(k1, "2"), p.pin(k2, "2")),
    ] {
        p.run(Command::Connect {
            id: ConnectionId::generate(),
            from: a,
            to: b,
            core: None,
            cross_section_mm2: None,
            color: Some("BK".into()),
        });
    }
    let t = p.table(SheetKind::Connections);
    let all = targets(&t, &[0, 1]);
    p.run(
        fill(p.model(), &all, &Field::CrossSection, "2,5")
            .unwrap()
            .unwrap(),
    );
    assert!(
        p.model()
            .connections
            .values()
            .all(|c| c.cross_section_mm2 == Some(2.5) && c.color.as_deref() == Some("BK"))
    );
    assert!(fill(p.model(), &all, &Field::CrossSection, "0").is_err());
    let t = p.table(SheetKind::Connections);
    assert_eq!(t.rows[0].cells[column(&t, &Field::CrossSection)], "2.5");

    let strip = StripId::generate();
    p.run(Command::CreateStrip {
        id: strip,
        tag: "X1".into(),
        placement: Placement::default(),
        description: String::new(),
    });
    p.run(Command::AddTerminals { strip, count: 12 });
    let t = p.table(SheetKind::Terminals);
    let positions: Vec<&str> = t.rows.iter().map(|r| r.cells[2].as_str()).collect();
    assert_eq!(positions[..3], ["1", "2", "3"], "strip order");
    assert_eq!(positions[11], "12");
    let bridged = targets(&t, &[3, 4]);
    p.run(
        fill(p.model(), &bridged, &Field::Bridge, "7")
            .unwrap()
            .unwrap(),
    );
    let t = p.table(SheetKind::Terminals);
    assert_eq!(t.rows[4].cells[column(&t, &Field::Bridge)], "7");
    assert!(fill(p.model(), &bridged, &Field::Bridge, "-1").is_err());
    assert!(
        fill(p.model(), &bridged, &Field::Potential, "x").is_err(),
        "read-only"
    );

    let cable = CableId::generate();
    p.run(Command::CreateCable {
        id: cable,
        tag: "W1".into(),
        placement: Placement::default(),
        cable_type: None,
        length_m: None,
    });
    let t = p.table(SheetKind::Cables);
    p.run(
        fill(p.model(), &targets(&t, &[0]), &Field::Length, "12.5")
            .unwrap()
            .unwrap(),
    );
    assert_eq!(p.model().cables[&cable].length_m, Some(12.5));
}

#[test]
fn replace_counts_occurrences_and_respects_case() {
    let mut p = P::new();
    p.device("K1", "Pump motor, pump side");
    p.device("K2", "Fan");
    let t = p.table(SheetKind::Devices);
    let description = column(&t, &Field::Description);
    let (command, count) =
        replace(p.model(), &t, &[0, 1], description, "pump", "Valve", false).unwrap();
    assert_eq!(count, 2);
    p.run(command.unwrap());
    let k1 = p.model().devices.values().find(|d| d.tag == "K1").unwrap();
    assert_eq!(k1.description, "Valve motor, Valve side");

    let t = p.table(SheetKind::Devices);
    let (command, count) =
        replace(p.model(), &t, &[0, 1], description, "valve", "x", true).unwrap();
    assert_eq!((command, count), (None, 0));
    assert_eq!(replace_in("ÄÖ äö", "äö", "-", false), ("- -".into(), 2));
}

#[test]
fn copy_produces_tab_separated_text_with_a_header() {
    let mut p = P::new();
    p.device("K1", "tab\there");
    let t = p.table(SheetKind::Devices);
    let description = column(&t, &Field::Description);
    let tsv = t.to_tsv(&[0], &[0, description]);
    assert_eq!(tsv, "Designation\tDescription\n-K1\ttab here\n");
}
