//! Tests of the Visio export.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};

use ec_command::{Command, History, PinRef, Session};
use ec_i18n::Localizer;
use ec_model::*;

use crate::drawing::Item;
use crate::*;

fn l() -> Localizer {
    Localizer::new("en-US", VISIO_RESOURCES)
}

struct Project {
    session: Session,
}

impl Project {
    fn new() -> Self {
        Self {
            session: Session::new(
                Model::new(ec_model::Project {
                    id: ProjectId::generate(),
                    rev: 1,
                    code: "P1".into(),
                    name: "Pump <station> & co".into(),
                }),
                History::default(),
            ),
        }
    }

    fn run(&mut self, command: Command) {
        self.session.execute(command).unwrap();
    }

    fn model(&self) -> &Model {
        self.session.model()
    }

    fn node(&mut self, aspect: Aspect, code: &str) -> NodeId {
        let id = NodeId::generate();
        self.run(Command::CreateNode {
            id,
            aspect,
            code: code.into(),
            parent: None,
            description: String::new(),
        });
        id
    }

    fn device(&mut self, tag: &str, placement: Placement, description: &str) -> DeviceId {
        let id = DeviceId::generate();
        self.run(Command::CreateDevice {
            id,
            tag: tag.into(),
            placement,
            article: None,
            description: description.into(),
        });
        id
    }

    fn pin(&self, owner: PinOwner, name: &str) -> PinId {
        self.model()
            .pins_of(owner)
            .find(|p| p.name == name)
            .unwrap()
            .id
    }

    fn connect(&mut self, from: PinId, to: PinId, core: Option<CoreId>) -> ConnectionId {
        let id = ConnectionId::generate();
        self.run(Command::Connect {
            id,
            from,
            to,
            core,
            cross_section_mm2: None,
            color: None,
        });
        id
    }

    fn strip(&mut self, tag: &str, placement: Placement, terminals: u32) -> StripId {
        let id = StripId::generate();
        self.run(Command::CreateStrip {
            id,
            tag: tag.into(),
            placement,
            description: String::new(),
        });
        self.run(Command::AddTerminals {
            strip: id,
            count: terminals,
        });
        id
    }
}

/// A sheet with a coil and a rotated contact joined by a wire, a terminal
/// strip in +L1 wired to a motor in +L2 through a cable.
fn pump_station() -> (Project, SymbolInstanceId) {
    let mut p = Project::new();
    let a1 = p.node(Aspect::Function, "A1");
    let l1 = p.node(Aspect::Location, "L1");
    let l2 = p.node(Aspect::Location, "L2");
    let at = |location| Placement {
        function: Some(a1),
        location: Some(location),
        product: None,
    };
    let sheet = SheetId::generate();
    p.run(Command::CreateSheet {
        id: sheet,
        number: 1,
        title: "Power".into(),
        function: Some(a1),
        width_mm: ec_schematic::A3_WIDTH,
        height_mm: ec_schematic::A3_HEIGHT,
        columns: ec_schematic::DEFAULT_COLUMNS,
    });
    let k1 = p.device("K1", at(l1), "Contactor <24 V> & coil");
    let s1 = p.device("S1", at(l2), "");
    let coil = SymbolInstanceId::generate();
    p.run(Command::PlaceSymbol {
        id: coil,
        sheet,
        device: k1,
        symbol: "coil".into(),
        x: 100.0,
        y: 80.0,
        rotation: 0,
    });
    let contact = SymbolInstanceId::generate();
    p.run(Command::PlaceSymbol {
        id: contact,
        sheet,
        device: s1,
        symbol: "no_contact".into(),
        x: 160.0,
        y: 120.0,
        rotation: 90,
    });
    p.run(Command::DrawWire {
        id: WireId::generate(),
        second_id: WireId::generate(),
        connection: ConnectionId::generate(),
        from: PinRef {
            instance: coil,
            index: 0,
        },
        to: PinRef {
            instance: contact,
            index: 0,
        },
    });

    let m1 = p.device("M1", at(l2), "");
    for name in ["U", "V"] {
        p.run(Command::AddPin {
            id: PinId::generate(),
            device: m1,
            name: name.into(),
        });
    }
    let x1 = p.strip("X1", at(l1), 3);
    let terminals: Vec<TerminalId> = p.model().terminals_of(x1).iter().map(|t| t.id).collect();
    p.run(Command::SetBridge {
        terminal: terminals[1],
        bridge: Some(1),
    });
    let cable_type = CableTypeId::generate();
    p.run(Command::CreateCableType {
        id: cable_type,
        name: "3x1.5".into(),
        cross_section_mm2: Some(1.5),
        shielded: true,
        core_names: vec!["1".into(), "2".into(), "3".into()],
    });
    let w1 = CableId::generate();
    p.run(Command::CreateCable {
        id: w1,
        tag: "W1".into(),
        placement: at(l1),
        cable_type: Some(cable_type),
        length_m: Some(25.0),
    });
    let cores: Vec<CoreId> = p.model().cores_of(w1).map(|k| k.id).collect();
    for (i, motor_pin) in ["U", "V"].into_iter().enumerate() {
        let terminal = p.pin(PinOwner::Terminal(terminals[i]), "1");
        let motor = p.pin(PinOwner::Device(m1), motor_pin);
        // Drawn from the field side, so side A must still be +L1.
        p.connect(motor, terminal, Some(cores[i]));
    }
    let k1_a2 = p.pin(PinOwner::Device(k1), "A2");
    let x1_2 = p.pin(PinOwner::Terminal(terminals[0]), "2");
    p.connect(k1_a2, x1_2, None);
    (p, coil)
}

fn unzip(bytes: &[u8]) -> HashMap<String, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut parts = HashMap::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let mut content = String::new();
        file.read_to_string(&mut content).unwrap();
        parts.insert(file.name().unwrap().into_owned(), content);
    }
    parts
}

fn check_entities(part: &str, s: &str) {
    for (i, _) in s.match_indices('&') {
        let rest = &s[i..];
        assert!(
            ["&amp;", "&lt;", "&gt;", "&quot;", "&apos;"]
                .iter()
                .any(|e| rest.starts_with(e)),
            "{part}: unescaped & in {:?}",
            &rest[..rest.len().min(20)]
        );
    }
}

/// Checks that tags are balanced, attribute quotes are paired and `&` is escaped.
fn check_xml(part: &str, xml: &str) {
    assert!(xml.starts_with("<?xml"), "{part}: no XML declaration");
    let mut stack: Vec<&str> = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        let text = &rest[..i];
        assert!(!text.contains('>'), "{part}: stray > in text {text:?}");
        check_entities(part, text);
        let j = i + rest[i..]
            .find('>')
            .unwrap_or_else(|| panic!("{part}: unclosed tag"));
        let tag = &rest[i + 1..j];
        rest = &rest[j + 1..];
        if tag.starts_with('?') {
            continue;
        }
        assert_eq!(
            tag.matches('"').count() % 2,
            0,
            "{part}: unpaired quote in <{tag}>"
        );
        check_entities(part, tag);
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(
                stack.pop(),
                Some(name.trim()),
                "{part}: mismatched </{name}>"
            );
            continue;
        }
        let name = tag.trim_end_matches('/').split_whitespace().next().unwrap();
        if !tag.ends_with('/') {
            stack.push(name);
        }
    }
    assert!(stack.is_empty(), "{part}: unclosed elements {stack:?}");
    assert!(
        rest.trim().is_empty(),
        "{part}: content after the root element"
    );
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let start = tag.find(&key)? + key.len();
    Some(&tag[start..start + tag[start..].find('"')?])
}

/// The opening tags of all elements called `name`.
fn tags<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let open = format!("<{name} ");
    xml.match_indices(&open)
        .map(|(i, _)| &xml[i..i + xml[i..].find('>').unwrap()])
        .collect()
}

/// Number of connection points defined in an XML fragment.
fn connection_rows(xml: &str) -> usize {
    match xml.find(r#"<Section N="Connection">"#) {
        Some(start) => {
            let section = &xml[start..start + xml[start..].find("</Section>").unwrap()];
            section.matches("<Row ").count()
        }
        None => 0,
    }
}

fn resolve(base: &str, target: &str) -> String {
    let mut parts: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
    for segment in target.split('/') {
        match segment {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            s => parts.push(s),
        }
    }
    parts.join("/")
}

#[test]
fn package_parts_are_well_formed_typed_and_linked() {
    let (p, _) = pump_station();
    let bytes = export(p.model(), VisioContent::ALL, &l()).unwrap();
    let parts = unzip(&bytes);
    for (name, content) in &parts {
        check_xml(name, content);
    }
    let types = &parts["[Content_Types].xml"];
    for name in parts.keys() {
        if name.ends_with(".rels") || name == "[Content_Types].xml" {
            continue;
        }
        assert!(
            types.contains(&format!(r#"PartName="/{name}""#)),
            "{name} has no content type"
        );
    }
    for override_tag in tags(types, "Override") {
        let part = attr(override_tag, "PartName")
            .unwrap()
            .trim_start_matches('/');
        assert!(
            parts.contains_key(part),
            "content type for missing part {part}"
        );
    }
    for (name, content) in parts.iter().filter(|(n, _)| n.ends_with(".rels")) {
        // `visio/_rels/document.xml.rels` belongs to `visio/document.xml`.
        let base = name.rsplit_once("_rels/").map_or("", |(dir, _)| dir);
        for rel in tags(content, "Relationship") {
            let target = resolve(base, attr(rel, "Target").unwrap());
            assert!(
                parts.contains_key(&target),
                "{name}: missing target {target}"
            );
        }
    }
    let rels = &parts["_rels/.rels"];
    assert!(rels.contains("relationships/document"));
    assert!(parts["visio/document.xml"].contains(r#"<StyleSheet ID="0" NameU="No Style""#));
}

#[test]
fn connectors_are_glued_to_existing_connection_points() {
    let (p, _) = pump_station();
    let parts = unzip(&export(p.model(), VisioContent::ALL, &l()).unwrap());
    let masters = &parts["visio/masters/masters.xml"];
    let master_rows: HashMap<&str, usize> = tags(masters, "Master")
        .into_iter()
        .map(|m| {
            let id = attr(m, "ID").unwrap();
            (
                id,
                connection_rows(&parts[&format!("visio/masters/master{id}.xml")]),
            )
        })
        .collect();
    let mut glued = 0;
    for (name, page) in parts
        .iter()
        .filter(|(n, _)| n.starts_with("visio/pages/page") && n.ends_with(".xml"))
    {
        let mut shapes: HashMap<&str, (Option<&str>, &str)> = HashMap::new();
        for (i, _) in page.match_indices("<Shape ") {
            let tag = &page[i..i + page[i..].find('>').unwrap()];
            let id = attr(tag, "ID").unwrap();
            // The shape's own cells end where its sub-shapes or the shape end.
            let body = &page[i..];
            let end = [body.find("</Shape>"), body.find("<Shapes>")]
                .into_iter()
                .flatten()
                .min()
                .unwrap();
            let previous = shapes.insert(id, (attr(tag, "Master"), &body[..end]));
            assert!(previous.is_none(), "{name}: duplicate shape ID {id}");
        }
        for connect in tags(page, "Connect") {
            let from = attr(connect, "FromSheet").unwrap();
            let to = attr(connect, "ToSheet").unwrap();
            let cell = attr(connect, "ToCell").unwrap();
            let n: usize = cell.strip_prefix("Connections.X").unwrap().parse().unwrap();
            let (master, body) = shapes[to];
            let rows = master.map_or_else(|| connection_rows(body), |m| master_rows[m]);
            assert!(
                (1..=rows).contains(&n),
                "{name}: {cell} on shape {to} with {rows} points"
            );
            assert_eq!(
                attr(connect, "ToPart"),
                Some((99 + n).to_string().as_str()),
                "{name}: ToPart of {cell}"
            );
            let (_, connector) = shapes[from];
            assert!(
                connector.contains(&format!("Sheet.{to}!Connections.X{n},")),
                "{name}: connector {from} has no glue formula for {cell}"
            );
            assert!(connector.contains(r#"<Cell N="ObjType" V="2"/>"#));
            glued += 1;
        }
    }
    // Glued ends: the sheet wire, 3 terminal connectors and 2 cores with a
    // connector on each side.
    assert_eq!(glued, 2 + 3 * 2 + 2 * 2 * 2);
}

#[test]
fn coordinates_are_converted_to_inches_with_y_up() {
    let (p, coil) = pump_station();
    let model = p.model();
    let instance = &model.symbol_instances[&coil];
    let (pin, _) = ec_schematic::pin_point(model, instance, 0).unwrap();
    let parts = unzip(&export(model, VisioContent::ALL, &l()).unwrap());
    let page = &parts["visio/pages/page1.xml"];
    let x = vsdx_num(f64::from(pin.x) / 25.4);
    let y = vsdx_num((297.0 - f64::from(pin.y)) / 25.4);
    assert!(
        page.contains(&format!(r#"<Cell N="BeginX" V="{x}" F="PAR(PNT("#)),
        "begin x {x} not found"
    );
    assert!(page.contains(&format!(r#"<Cell N="BeginY" V="{y}" F="PAR(PNT("#)));
    let pages = &parts["visio/pages/pages.xml"];
    assert!(
        pages.contains(r#"<Cell N="PageWidth" V="16.535433"/>"#),
        "A3 width"
    );
}

fn vsdx_num(v: f64) -> String {
    let s = format!("{v:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[test]
fn drawing_contains_pages_masters_texts_and_data() {
    let (p, _) = pump_station();
    let drawing = build(p.model(), VisioContent::ALL, &l());
    let names: Vec<&str> = drawing.pages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Sheet 1 Power",
            "Terminal diagram =A1+L1-X1",
            "Cable diagram"
        ]
    );
    let masters: Vec<&str> = drawing.masters.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        masters,
        ["coil", "no_contact", "Terminal box", "Cable core"]
    );

    let symbols: Vec<_> = drawing.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Symbol(s) => Some(s),
            _ => None,
        })
        .collect();
    let k1 = symbols
        .iter()
        .find(|s| s.data[0].value == "=A1+L1-K1")
        .unwrap();
    assert_eq!(k1.data[2].value, "Contactor <24 V> & coil");
    assert!(
        k1.texts.iter().any(|t| t.text == "=A1+L1-K1"),
        "designation grouped"
    );
    assert!(k1.texts.iter().any(|t| t.text == "A1"), "pin names grouped");
    let s1 = symbols.iter().find(|s| s.rotation == 90).unwrap();
    assert_eq!(s1.data[0].value, "=A1+L2-S1");

    // Cable diagram: side A is the strip's location even though the
    // connections were drawn from the motor.
    let cores: Vec<_> = drawing.pages[2]
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Symbol(s) => Some(s),
            _ => None,
        })
        .collect();
    assert_eq!(cores.len(), 3);
    assert_eq!(cores[0].data[2].value, "=A1+L1-X1:1:1");
    assert_eq!(cores[0].data[3].value, "=A1+L2-M1:U");
    assert_eq!(cores[2].data[2].value, "", "unused core");
    let heading = drawing.pages[2]
        .items
        .iter()
        .any(|i| matches!(i, Item::Text(t) if t.text == "=A1+L1-W1   3x1.5   25 m   shielded"));
    assert!(heading);
}

#[test]
fn texts_are_escaped_and_rotation_becomes_a_visio_angle() {
    let (p, _) = pump_station();
    let parts = unzip(&export(p.model(), VisioContent::ALL, &l()).unwrap());
    let page = &parts["visio/pages/page1.xml"];
    assert!(page.contains(r#"V="Contactor &lt;24 V&gt; &amp; coil" U="STR""#));
    assert!(page.contains(r#"<Cell N="Angle" V="-1.570796"/>"#));
    assert!(parts["docProps/core.xml"].contains("P1 – Pump &lt;station&gt; &amp; co"));
}

#[test]
fn long_terminal_strips_continue_on_further_pages() {
    let mut p = Project::new();
    p.strip("X9", Placement::default(), 70);
    let content = VisioContent {
        sheets: false,
        terminals: true,
        cables: false,
    };
    let drawing = build(p.model(), content, &l());
    assert_eq!(drawing.pages.len(), 3);
    let terminals: usize = drawing
        .pages
        .iter()
        .map(|page| {
            page.items
                .iter()
                .filter(|i| matches!(i, Item::Symbol(_)))
                .count()
        })
        .sum();
    assert_eq!(terminals, 70);
    let parts = unzip(&export(p.model(), content, &l()).unwrap());
    let pages = &parts["visio/pages/pages.xml"];
    let names: HashSet<&str> = tags(pages, "Page")
        .into_iter()
        .map(|t| attr(t, "NameU").unwrap())
        .collect();
    assert_eq!(names.len(), 3, "page names must be unique: {names:?}");
    assert!(names.contains("Terminal diagram -X9 (3)"));
}

#[test]
fn empty_content_is_reported() {
    let p = Project::new();
    assert_eq!(
        export(p.model(), VisioContent::ALL, &l()),
        Err(VisioError::Empty)
    );
    assert!(
        l().localize(&VisioError::Empty)
            .starts_with("Nothing to export")
    );
}
