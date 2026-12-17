//! Building worksheet tables from the model, filtering and copying.

use std::collections::HashMap;

use ec_i18n::Localizer;
use ec_model::{
    Aspect, DeviceId, Model, ObjectKind, ObjectRef, Pin, PinId, PinOwner, Placement, SymbolRole,
};
use ec_rules::designation::{self, natural_cmp};
use ec_rules::potential;

use crate::SheetKind;

/// What a column shows (and, if editable, changes).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Field {
    Designation,
    Tag,
    Article,
    Description,
    Function,
    Location,
    Pins,
    SheetLocation,
    /// An extensible device attribute, by key.
    Attribute(String),
    Strip,
    Terminal,
    Position,
    Bridge,
    Potential,
    External,
    Internal,
    CableType,
    Cores,
    CoresUsed,
    Length,
    From,
    To,
    Cable,
    Core,
    CrossSection,
    Color,
}

impl Field {
    pub fn editable(&self) -> bool {
        matches!(
            self,
            Field::Tag
                | Field::Description
                | Field::Attribute(_)
                | Field::Terminal
                | Field::Bridge
                | Field::Length
                | Field::CrossSection
                | Field::Color
        )
    }

    fn title_id(&self) -> &'static str {
        match self {
            Field::Designation => "worksheet-col-designation",
            Field::Tag => "worksheet-col-tag",
            Field::Article => "worksheet-col-article",
            Field::Description => "worksheet-col-description",
            Field::Function => "worksheet-col-function",
            Field::Location => "worksheet-col-location",
            Field::Pins => "worksheet-col-pins",
            Field::SheetLocation => "worksheet-col-sheet-location",
            Field::Attribute(_) => "",
            Field::Strip => "worksheet-col-strip",
            Field::Terminal => "worksheet-col-terminal",
            Field::Position => "worksheet-col-position",
            Field::Bridge => "worksheet-col-bridge",
            Field::Potential => "worksheet-col-potential",
            Field::External => "worksheet-col-external",
            Field::Internal => "worksheet-col-internal",
            Field::CableType => "worksheet-col-cable-type",
            Field::Cores => "worksheet-col-cores",
            Field::CoresUsed => "worksheet-col-cores-used",
            Field::Length => "worksheet-col-length",
            Field::From => "worksheet-col-from",
            Field::To => "worksheet-col-to",
            Field::Cable => "worksheet-col-cable",
            Field::Core => "worksheet-col-core",
            Field::CrossSection => "worksheet-col-cross-section",
            Field::Color => "worksheet-col-color",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Column {
    pub field: Field,
    pub title: String,
}

impl Column {
    pub fn editable(&self) -> bool {
        self.field.editable()
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub target: ObjectRef,
    pub cells: Vec<String>,
}

/// A worksheet: columns and rows, sorted naturally by the first column.
#[derive(Clone, PartialEq, Debug)]
pub struct Table {
    pub kind: SheetKind,
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
}

/// Rows are shown when every word occurs in one of the searched cells
/// (case-insensitive); `column` limits the search to one column.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Filter {
    pub text: String,
    pub column: Option<usize>,
}

/// A number without trailing zeros.
pub fn format_number(value: f64) -> String {
    let s = format!("{value:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl Table {
    pub fn column_of(&self, field: &Field) -> Option<usize> {
        self.columns.iter().position(|c| &c.field == field)
    }

    pub fn row_of(&self, target: ObjectRef) -> Option<usize> {
        self.rows.iter().position(|r| r.target == target)
    }

    /// Indices of the rows matching the filter, in table order.
    pub fn visible(&self, filter: &Filter) -> Vec<usize> {
        let words: Vec<String> = filter
            .text
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        if words.is_empty() {
            return (0..self.rows.len()).collect();
        }
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                let cells: Vec<String> = match filter.column.and_then(|c| row.cells.get(c)) {
                    Some(cell) => vec![cell.to_lowercase()],
                    None => row.cells.iter().map(|c| c.to_lowercase()).collect(),
                };
                words.iter().all(|w| cells.iter().any(|c| c.contains(w)))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Tab-separated text of the given columns and rows, with a header line.
    pub fn to_tsv(&self, rows: &[usize], columns: &[usize]) -> String {
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        let mut out = columns
            .iter()
            .map(|&c| clean(&self.columns[c].title))
            .collect::<Vec<_>>()
            .join("\t");
        out.push('\n');
        for &r in rows {
            let line: Vec<String> = columns
                .iter()
                .map(|&c| clean(&self.rows[r].cells[c]))
                .collect();
            out.push_str(&line.join("\t"));
            out.push('\n');
        }
        out
    }
}

fn node_text(model: &Model, placement: &Placement, aspect: Aspect) -> String {
    placement
        .get(aspect)
        .map(|n| designation::node(model, n))
        .unwrap_or_default()
}

fn pin_text(model: &Model, pin: PinId) -> String {
    model
        .pins
        .get(&pin)
        .map(|p| designation::pin(model, p))
        .unwrap_or_default()
}

fn columns(model: &Model, kind: SheetKind, l: &Localizer) -> Vec<Column> {
    let fields = match kind {
        SheetKind::Devices => vec![
            Field::Designation,
            Field::Tag,
            Field::Article,
            Field::Description,
            Field::Function,
            Field::Location,
            Field::Pins,
            Field::SheetLocation,
        ],
        SheetKind::Terminals => vec![
            Field::Strip,
            Field::Terminal,
            Field::Position,
            Field::Bridge,
            Field::Potential,
            Field::External,
            Field::Internal,
        ],
        SheetKind::Cables => vec![
            Field::Designation,
            Field::CableType,
            Field::Cores,
            Field::CoresUsed,
            Field::Length,
        ],
        SheetKind::Connections => vec![
            Field::From,
            Field::To,
            Field::Cable,
            Field::Core,
            Field::CrossSection,
            Field::Color,
            Field::Potential,
        ],
    };
    let mut columns: Vec<Column> = fields
        .into_iter()
        .map(|field| Column {
            title: l.text(field.title_id()),
            field,
        })
        .collect();
    if kind == SheetKind::Devices {
        let mut defs: Vec<_> = model.attribute_defs.values().collect();
        defs.sort_by(|a, b| natural_cmp(&a.key, &b.key));
        columns.extend(defs.into_iter().map(|d| Column {
            title: match &d.unit {
                Some(unit) if !unit.is_empty() => format!("{} ({unit})", d.key),
                _ => d.key.clone(),
            },
            field: Field::Attribute(d.key.clone()),
        }));
    }
    columns
}

fn device_rows(model: &Model, columns: &[Column]) -> Vec<Row> {
    let mut pins: HashMap<DeviceId, usize> = HashMap::new();
    for pin in model.pins.values() {
        if let PinOwner::Device(d) = pin.owner {
            *pins.entry(d).or_default() += 1;
        }
    }
    let mut locations: HashMap<DeviceId, String> = HashMap::new();
    for i in model.symbol_instances.values() {
        if i.role == SymbolRole::Main
            && let Some(location) = ec_schematic::location(model, i)
        {
            locations.insert(i.device, location.to_string());
        }
    }
    model
        .devices
        .values()
        .map(|d| Row {
            target: ObjectRef::new(ObjectKind::Device, d.id.as_uuid()),
            cells: columns
                .iter()
                .map(|c| match &c.field {
                    Field::Designation => designation::device(model, d),
                    Field::Tag => d.tag.clone(),
                    Field::Article => d
                        .article
                        .and_then(|a| model.articles.get(&a))
                        .map(|a| a.part_number.clone())
                        .unwrap_or_default(),
                    Field::Description => d.description.clone(),
                    Field::Function => node_text(model, &d.placement, Aspect::Function),
                    Field::Location => node_text(model, &d.placement, Aspect::Location),
                    Field::Pins => pins.get(&d.id).copied().unwrap_or(0).to_string(),
                    Field::SheetLocation => locations.get(&d.id).cloned().unwrap_or_default(),
                    Field::Attribute(key) => d
                        .attributes
                        .get(key)
                        .map(ToString::to_string)
                        .unwrap_or_default(),
                    _ => String::new(),
                })
                .collect(),
        })
        .collect()
}

/// Targets of the connections at `pins`, joined in natural order.
fn targets(model: &Model, pins: &[&Pin]) -> String {
    let mut out: Vec<String> = pins
        .iter()
        .flat_map(|p| {
            model.connections_of(p.id).map(|c| {
                let other = if c.from == p.id { c.to } else { c.from };
                pin_text(model, other)
            })
        })
        .collect();
    out.sort_by(|a, b| natural_cmp(a, b));
    out.join(", ")
}

fn terminal_rows(model: &Model, columns: &[Column]) -> Vec<Row> {
    let labels = potential::labels(model);
    let mut rows = Vec::new();
    for strip in model.strips.values() {
        let strip_name = designation::strip(model, strip);
        for (index, t) in model.terminals_of(strip.id).into_iter().enumerate() {
            let mut pins: Vec<&Pin> = model.pins_of(PinOwner::Terminal(t.id)).collect();
            pins.sort_by(|a, b| natural_cmp(&a.name, &b.name));
            // The first pin is the external side, the others the internal side.
            let split = pins.len().min(1);
            rows.push(Row {
                target: ObjectRef::new(ObjectKind::Terminal, t.id.as_uuid()),
                cells: columns
                    .iter()
                    .map(|c| match &c.field {
                        Field::Strip => strip_name.clone(),
                        Field::Terminal => t.name.clone(),
                        Field::Position => (index + 1).to_string(),
                        Field::Bridge => t.bridge.map(|b| b.to_string()).unwrap_or_default(),
                        Field::Potential => pins
                            .iter()
                            .find_map(|p| labels.of_pin(p.id))
                            .unwrap_or_default()
                            .to_owned(),
                        Field::External => targets(model, &pins[..split]),
                        Field::Internal => targets(model, &pins[split..]),
                        _ => String::new(),
                    })
                    .collect(),
            });
        }
    }
    rows
}

fn cable_rows(model: &Model, columns: &[Column]) -> Vec<Row> {
    model
        .cables
        .values()
        .map(|cable| {
            let cores: Vec<_> = model.cores_of(cable.id).map(|k| k.id).collect();
            let used = model
                .connections
                .values()
                .filter(|c| c.core.is_some_and(|k| cores.contains(&k)))
                .count();
            Row {
                target: ObjectRef::new(ObjectKind::Cable, cable.id.as_uuid()),
                cells: columns
                    .iter()
                    .map(|c| match &c.field {
                        Field::Designation => designation::cable(model, cable),
                        Field::CableType => cable
                            .cable_type
                            .and_then(|t| model.cable_types.get(&t))
                            .map(|t| t.name.clone())
                            .unwrap_or_default(),
                        Field::Cores => cores.len().to_string(),
                        Field::CoresUsed => used.to_string(),
                        Field::Length => cable.length_m.map(format_number).unwrap_or_default(),
                        _ => String::new(),
                    })
                    .collect(),
            }
        })
        .collect()
}

fn connection_rows(model: &Model, columns: &[Column]) -> Vec<Row> {
    let labels = potential::labels(model);
    model
        .connections
        .values()
        .map(|conn| {
            let core = conn.core.and_then(|k| model.cores.get(&k));
            Row {
                target: ObjectRef::new(ObjectKind::Connection, conn.id.as_uuid()),
                cells: columns
                    .iter()
                    .map(|c| match &c.field {
                        Field::From => pin_text(model, conn.from),
                        Field::To => pin_text(model, conn.to),
                        Field::Cable => core
                            .and_then(|k| model.cables.get(&k.cable))
                            .map(|cable| designation::cable(model, cable))
                            .unwrap_or_default(),
                        Field::Core => core.map(|k| k.name.clone()).unwrap_or_default(),
                        Field::CrossSection => conn
                            .cross_section_mm2
                            .map(format_number)
                            .unwrap_or_default(),
                        Field::Color => conn.color.clone().unwrap_or_default(),
                        Field::Potential => labels.of_pin(conn.from).unwrap_or_default().to_owned(),
                        _ => String::new(),
                    })
                    .collect(),
            }
        })
        .collect()
}

/// Builds the worksheet of one object class.
pub fn build(model: &Model, kind: SheetKind, l: &Localizer) -> Table {
    let columns = columns(model, kind, l);
    let mut rows = match kind {
        SheetKind::Devices => device_rows(model, &columns),
        SheetKind::Terminals => terminal_rows(model, &columns),
        SheetKind::Cables => cable_rows(model, &columns),
        SheetKind::Connections => connection_rows(model, &columns),
    };
    let position = columns.iter().position(|c| c.field == Field::Position);
    rows.sort_by(|a, b| {
        natural_cmp(&a.cells[0], &b.cells[0]).then_with(|| match position {
            Some(p) => natural_cmp(&a.cells[p], &b.cells[p]),
            None => a.cells[1..].cmp(&b.cells[1..]),
        })
    });
    Table {
        kind,
        columns,
        rows,
    }
}
