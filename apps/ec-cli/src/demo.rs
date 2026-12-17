//! Generated demo / benchmark project: many devices and one large sheet with
//! thousands of symbols joined by wires (real model objects).

use ec_model::{
    Article, ArticleId, Aspect, Connection, ConnectionId, Device, DeviceId, Model, NodeId, Object,
    Pin, PinId, PinOwner, Placement, Project, ProjectId, Sheet, SheetId, StructureNode,
    SymbolInstance, SymbolInstanceId, SymbolRole, Wire, WireEnd, WireId,
};

const COLUMNS: usize = 100;
const SPACING_X: f32 = 32.0;
const SPACING_Y: f32 = 32.0;
const MARGIN: f32 = 24.0;
const FUNCTIONS: usize = 20;
const LOCATIONS: usize = 4;

/// (tag letter, part number, symbol, pin names, description)
const KINDS: [(&str, &str, &str, [&str; 2], &str); 3] = [
    ("K", "CT-24-1NO", "coil", ["A1", "A2"], "Contactor coil"),
    (
        "S",
        "PB-1NO",
        "no_contact",
        ["13", "14"],
        "Push-button, normally open",
    ),
    (
        "B",
        "LS-1NC",
        "nc_contact",
        ["11", "12"],
        "Limit switch, normally closed",
    ),
];

fn put_node(model: &mut Model, aspect: Aspect, code: String, description: String) -> NodeId {
    let id = NodeId::generate();
    model.put(Object::Node(StructureNode {
        id,
        rev: 1,
        aspect,
        code,
        description,
        parent: None,
    }));
    id
}

/// Builds a project with `devices` devices, `symbols` of which are drawn on sheet 1.
pub fn generate(code: &str, name: &str, devices: usize, symbols: usize) -> Model {
    let symbols = symbols.min(devices);
    let mut model = Model::new(Project {
        id: ProjectId::generate(),
        rev: 1,
        code: code.into(),
        name: name.into(),
    });
    let functions: Vec<NodeId> = (1..=FUNCTIONS)
        .map(|i| {
            put_node(
                &mut model,
                Aspect::Function,
                format!("A{i}"),
                format!("Unit {i}"),
            )
        })
        .collect();
    let locations: Vec<NodeId> = (1..=LOCATIONS)
        .map(|i| {
            put_node(
                &mut model,
                Aspect::Location,
                format!("L{i}"),
                format!("Cabinet {i}"),
            )
        })
        .collect();
    let articles: Vec<ArticleId> = KINDS
        .iter()
        .map(|(_, part, _, pins, description)| {
            let id = ArticleId::generate();
            model.put(Object::Article(Article {
                id,
                rev: 1,
                part_number: (*part).into(),
                manufacturer: "ACME".into(),
                description: (*description).into(),
                pin_names: pins.iter().map(|p| (*p).to_string()).collect(),
            }));
            id
        })
        .collect();

    let rows = symbols.div_ceil(COLUMNS).max(1);
    let sheet = SheetId::generate();
    model.put(Object::Sheet(Sheet {
        id: sheet,
        rev: 1,
        number: 1,
        title: "Benchmark".into(),
        function: None,
        width_mm: COLUMNS.min(symbols.max(1)) as f32 * SPACING_X + 2.0 * MARGIN,
        height_mm: rows as f32 * SPACING_Y + 2.0 * MARGIN,
        columns: COLUMNS.min(symbols.max(1)) as u32,
    }));

    let mut placed: Vec<(SymbolInstanceId, [PinId; 2])> = Vec::with_capacity(symbols);
    for i in 0..devices {
        let kind = i % KINDS.len();
        let (letter, _, symbol, pin_names, description) = KINDS[kind];
        let id = DeviceId::generate();
        model.put(Object::Device(Device {
            id,
            rev: 1,
            tag: format!("{letter}{}", i / (KINDS.len() * FUNCTIONS) + 1),
            placement: Placement {
                function: Some(functions[(i / KINDS.len()) % FUNCTIONS]),
                location: Some(locations[i % LOCATIONS]),
                product: None,
            },
            article: Some(articles[kind]),
            description: description.into(),
            attributes: Default::default(),
        }));
        let pins = pin_names.map(|name| {
            let pin = PinId::generate();
            model.put(Object::Pin(Pin {
                id: pin,
                rev: 1,
                owner: PinOwner::Device(id),
                name: name.into(),
            }));
            pin
        });
        if i < symbols {
            let instance = SymbolInstanceId::generate();
            model.put(Object::SymbolInstance(SymbolInstance {
                id: instance,
                rev: 1,
                sheet,
                device: id,
                symbol: symbol.into(),
                x: MARGIN + (i % COLUMNS) as f32 * SPACING_X + SPACING_X / 2.0,
                y: MARGIN + (i / COLUMNS) as f32 * SPACING_Y + SPACING_Y / 2.0,
                rotation: 0,
                role: SymbolRole::Main,
                pins: pins.map(Some).to_vec(),
            }));
            placed.push((instance, pins));
        }
    }
    for i in 0..placed.len().saturating_sub(COLUMNS) {
        let (upper, upper_pins) = placed[i];
        let (lower, lower_pins) = placed[i + COLUMNS];
        let connection = ConnectionId::generate();
        model.put(Object::Connection(Connection {
            id: connection,
            rev: 1,
            from: upper_pins[1],
            to: lower_pins[0],
            core: None,
            cross_section_mm2: None,
            color: None,
            potential_name: None,
        }));
        model.put(Object::Wire(Wire {
            id: WireId::generate(),
            rev: 1,
            sheet,
            connection,
            from: WireEnd::Pin {
                instance: upper,
                index: 1,
            },
            to: WireEnd::Pin {
                instance: lower,
                index: 0,
            },
            vertices: Vec::new(),
        }));
    }
    model
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_is_consistent() {
        let model = generate("D", "Demo", 900, 450);
        assert_eq!(model.devices.len(), 900);
        assert_eq!(model.symbol_instances.len(), 450);
        assert_eq!(model.wires.len(), 350);
        assert!(ec_rules::designation::duplicates(&model).is_empty());
        for object in model.objects() {
            model.check_references(&object).unwrap();
        }
        assert!(ec_rules::check::run(&model).is_empty());
        assert!(ec_schematic::check::run(&model).is_empty());
    }
}
