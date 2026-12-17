//! Builds report content from the project model.

use std::collections::{BTreeMap, BTreeSet};

use ec_model::{Connection, Model, Pin, PinId, PinOwner};
use ec_rules::designation::{self, natural_cmp};
use ec_rules::potential;

use crate::report::{Align, Cell, Column, Report, ReportKind, Section};

pub fn build(model: &Model, kind: ReportKind) -> Report {
    let (columns, sections) = match kind {
        ReportKind::TerminalDiagram => terminal_diagram(model),
        ReportKind::WiringList => wiring_list(model),
        ReportKind::CableList => cable_list(model),
        ReportKind::Bom => bom(model),
    };
    Report {
        kind,
        project_code: model.project.code.clone(),
        project_name: model.project.name.clone(),
        columns,
        sections,
    }
}

fn column(header: &'static str, width_mm: f32, align: Align) -> Column {
    Column {
        header,
        width_mm,
        align,
    }
}

fn sorted_join(mut values: Vec<String>) -> String {
    values.sort_by(|a, b| natural_cmp(a, b));
    values.dedup();
    values.join(", ")
}

/// Designation of the device or terminal strip owning a pin.
fn owner_designation(model: &Model, pin: &Pin) -> String {
    match pin.owner {
        PinOwner::Device(d) => model
            .devices
            .get(&d)
            .map(|d| designation::device(model, d))
            .unwrap_or_default(),
        PinOwner::Terminal(t) => model
            .terminals
            .get(&t)
            .and_then(|t| model.strips.get(&t.strip))
            .map(|s| designation::strip(model, s))
            .unwrap_or_default(),
    }
}

fn pin_designation(model: &Model, pin: PinId) -> String {
    model
        .pins
        .get(&pin)
        .map(|p| designation::pin(model, p))
        .unwrap_or_default()
}

fn core_designation(model: &Model, connection: &Connection) -> String {
    connection
        .core
        .and_then(|c| model.cores.get(&c))
        .map(|c| designation::core(model, c))
        .unwrap_or_default()
}

/// The connection's cross-section, or that of the cable type carrying it.
fn cross_section(model: &Model, connection: &Connection) -> Option<f64> {
    connection.cross_section_mm2.or_else(|| {
        connection
            .core
            .and_then(|c| model.cores.get(&c))
            .and_then(|c| model.cables.get(&c.cable))
            .and_then(|c| c.cable_type)
            .and_then(|t| model.cable_types.get(&t))
            .and_then(|t| t.cross_section_mm2)
    })
}

fn terminal_diagram(model: &Model) -> (Vec<Column>, Vec<Section>) {
    let columns = vec![
        column("report-col-external-target", 55.0, Align::Left),
        column("report-col-external-core", 30.0, Align::Left),
        column("report-col-terminal", 18.0, Align::Center),
        column("report-col-bridge", 14.0, Align::Center),
        column("report-col-internal-core", 30.0, Align::Left),
        column("report-col-internal-target", 55.0, Align::Left),
        column("report-col-potential", 30.0, Align::Left),
    ];
    let labels = potential::labels(model);
    let mut strips: Vec<_> = model
        .strips
        .values()
        .map(|s| (designation::strip(model, s), s))
        .collect();
    strips.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    let sections = strips
        .into_iter()
        .map(|(heading, strip)| {
            let rows = model
                .terminals_of(strip.id)
                .into_iter()
                .map(|terminal| {
                    let mut pins: Vec<&Pin> =
                        model.pins_of(PinOwner::Terminal(terminal.id)).collect();
                    pins.sort_by(|a, b| natural_cmp(&a.name, &b.name));
                    // The first pin is the external side, the others the internal side.
                    let side = |pins: &[&Pin]| {
                        let mut targets = Vec::new();
                        let mut cores = Vec::new();
                        for pin in pins {
                            for c in model.connections_of(pin.id) {
                                let other = if c.from == pin.id { c.to } else { c.from };
                                targets.push(pin_designation(model, other));
                                cores.push(core_designation(model, c));
                            }
                        }
                        cores.retain(|c| !c.is_empty());
                        (sorted_join(targets), sorted_join(cores))
                    };
                    let split = pins.len().min(1);
                    let (ext_targets, ext_cores) = side(&pins[..split]);
                    let (int_targets, int_cores) = side(&pins[split..]);
                    let potential = pins
                        .iter()
                        .find_map(|p| labels.of_pin(p.id))
                        .unwrap_or_default();
                    vec![
                        Cell::text(ext_targets),
                        Cell::text(ext_cores),
                        Cell::text(terminal.name.as_str()),
                        Cell::number(terminal.bridge.map(f64::from)),
                        Cell::text(int_cores),
                        Cell::text(int_targets),
                        Cell::text(potential),
                    ]
                })
                .collect();
            let heading = if strip.description.is_empty() {
                heading
            } else {
                format!("{heading}  {}", strip.description)
            };
            Section {
                heading: Some(Cell::Text(heading)),
                rows,
            }
        })
        .collect();
    (columns, sections)
}

fn wiring_list(model: &Model) -> (Vec<Column>, Vec<Section>) {
    let columns = vec![
        column("report-col-number", 10.0, Align::Right),
        column("report-col-from", 50.0, Align::Left),
        column("report-col-to", 50.0, Align::Left),
        column("report-col-cable", 30.0, Align::Left),
        column("report-col-core", 14.0, Align::Left),
        column("report-col-cross-section", 22.0, Align::Right),
        column("report-col-color", 18.0, Align::Left),
        column("report-col-potential", 30.0, Align::Left),
    ];
    let labels = potential::labels(model);
    let mut connections: Vec<_> = model
        .connections
        .values()
        .map(|c| {
            (
                pin_designation(model, c.from),
                pin_designation(model, c.to),
                c,
            )
        })
        .collect();
    connections.sort_by(|a, b| natural_cmp(&a.0, &b.0).then_with(|| natural_cmp(&a.1, &b.1)));
    let rows = connections
        .into_iter()
        .enumerate()
        .map(|(i, (from, to, c))| {
            let core = c.core.and_then(|k| model.cores.get(&k));
            vec![
                Cell::Number((i + 1) as f64),
                Cell::text(from),
                Cell::text(to),
                Cell::text(
                    core.and_then(|k| model.cables.get(&k.cable))
                        .map(|cable| designation::cable(model, cable))
                        .unwrap_or_default(),
                ),
                Cell::text(core.map(|k| k.name.clone()).unwrap_or_default()),
                Cell::number(cross_section(model, c)),
                Cell::text(c.color.clone().unwrap_or_default()),
                Cell::text(labels.of_pin(c.from).unwrap_or_default()),
            ]
        })
        .collect();
    (
        columns,
        vec![Section {
            heading: None,
            rows,
        }],
    )
}

fn cable_list(model: &Model) -> (Vec<Column>, Vec<Section>) {
    let columns = vec![
        column("report-col-cable", 32.0, Align::Left),
        column("report-col-type", 36.0, Align::Left),
        column("report-col-cores", 14.0, Align::Right),
        column("report-col-cores-used", 14.0, Align::Right),
        column("report-col-cross-section", 22.0, Align::Right),
        column("report-col-shielded", 18.0, Align::Center),
        column("report-col-length", 18.0, Align::Right),
        column("report-col-from", 50.0, Align::Left),
        column("report-col-to", 50.0, Align::Left),
    ];
    let mut cables: Vec<_> = model
        .cables
        .values()
        .map(|c| (designation::cable(model, c), c))
        .collect();
    cables.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    let rows = cables
        .into_iter()
        .map(|(name, cable)| {
            let cable_type = cable.cable_type.and_then(|t| model.cable_types.get(&t));
            let cores: BTreeSet<_> = model.cores_of(cable.id).map(|k| k.id).collect();
            let carried: Vec<&Connection> = model
                .connections
                .values()
                .filter(|c| c.core.is_some_and(|k| cores.contains(&k)))
                .collect();
            let used: BTreeSet<_> = carried.iter().filter_map(|c| c.core).collect();
            let ends = |pick: fn(&Connection) -> PinId| {
                sorted_join(
                    carried
                        .iter()
                        .filter_map(|c| model.pins.get(&pick(c)))
                        .map(|p| owner_designation(model, p))
                        .collect(),
                )
            };
            vec![
                Cell::text(name),
                Cell::text(cable_type.map(|t| t.name.clone()).unwrap_or_default()),
                Cell::Number(cores.len() as f64),
                Cell::Number(used.len() as f64),
                Cell::number(cable_type.and_then(|t| t.cross_section_mm2)),
                match cable_type {
                    Some(t) if t.shielded => Cell::Term("report-yes"),
                    Some(_) => Cell::Term("report-no"),
                    None => Cell::Empty,
                },
                Cell::number(cable.length_m),
                Cell::text(ends(|c| c.from)),
                Cell::text(ends(|c| c.to)),
            ]
        })
        .collect();
    (
        columns,
        vec![Section {
            heading: None,
            rows,
        }],
    )
}

fn bom(model: &Model) -> (Vec<Column>, Vec<Section>) {
    let columns = vec![
        column("report-col-part-number", 40.0, Align::Left),
        column("report-col-manufacturer", 34.0, Align::Left),
        column("report-col-description", 60.0, Align::Left),
        column("report-col-quantity", 18.0, Align::Right),
        column("report-col-unit", 14.0, Align::Center),
        column("report-col-designations", 100.0, Align::Left),
    ];

    let mut by_article: BTreeMap<_, Vec<String>> = BTreeMap::new();
    let mut without_article = Vec::new();
    for d in model.devices.values() {
        let name = designation::device(model, d);
        match d.article.filter(|a| model.articles.contains_key(a)) {
            Some(a) => by_article.entry(a).or_default().push(name),
            None => without_article.push(name),
        }
    }
    let mut device_rows: Vec<(String, Vec<Cell>)> = by_article
        .into_iter()
        .map(|(a, names)| {
            let article = &model.articles[&a];
            (
                article.part_number.clone(),
                vec![
                    Cell::text(article.part_number.as_str()),
                    Cell::text(article.manufacturer.as_str()),
                    Cell::text(article.description.as_str()),
                    Cell::Number(names.len() as f64),
                    Cell::Term("report-unit-piece"),
                    Cell::text(sorted_join(names)),
                ],
            )
        })
        .collect();
    device_rows.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    let mut devices: Vec<Vec<Cell>> = device_rows.into_iter().map(|(_, r)| r).collect();
    if !without_article.is_empty() {
        devices.push(vec![
            Cell::Term("report-no-article"),
            Cell::Empty,
            Cell::Empty,
            Cell::Number(without_article.len() as f64),
            Cell::Term("report-unit-piece"),
            Cell::text(sorted_join(without_article)),
        ]);
    }

    let mut by_type: BTreeMap<_, Vec<&ec_model::Cable>> = BTreeMap::new();
    for c in model.cables.values() {
        if let Some(t) = c.cable_type.filter(|t| model.cable_types.contains_key(t)) {
            by_type.entry(t).or_default().push(c);
        }
    }
    let mut cable_rows: Vec<(String, Vec<Cell>)> = by_type
        .into_iter()
        .map(|(t, cables)| {
            let cable_type = &model.cable_types[&t];
            let lengths: Option<Vec<f64>> = cables.iter().map(|c| c.length_m).collect();
            // Cables are counted in metres when every length is known.
            let (quantity, unit) = match lengths {
                Some(l) => (l.iter().sum(), "report-unit-metre"),
                None => (cables.len() as f64, "report-unit-piece"),
            };
            (
                cable_type.name.clone(),
                vec![
                    Cell::text(cable_type.name.as_str()),
                    Cell::Empty,
                    Cell::Empty,
                    Cell::Number(quantity),
                    Cell::Term(unit),
                    Cell::text(sorted_join(
                        cables
                            .iter()
                            .map(|c| designation::cable(model, c))
                            .collect(),
                    )),
                ],
            )
        })
        .collect();
    cable_rows.sort_by(|a, b| natural_cmp(&a.0, &b.0));

    let mut sections = vec![Section {
        heading: Some(Cell::Term("report-section-devices")),
        rows: devices,
    }];
    if !cable_rows.is_empty() {
        sections.push(Section {
            heading: Some(Cell::Term("report-section-cables")),
            rows: cable_rows.into_iter().map(|(_, r)| r).collect(),
        });
    }
    (columns, sections)
}
