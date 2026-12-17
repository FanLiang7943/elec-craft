//! Schematic consistency checks, including the consistency between sheets
//! and the engineering model.

use std::collections::{HashMap, HashSet};

use ec_core::{Localizable, Message};
use ec_model::{ConnectionId, Model, PinId, SymbolInstanceId, SymbolRole, WireEnd};
use ec_rules::designation;

use crate::geometry::symbol_of;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SchematicIssue {
    /// A device pin is drawn on more than one symbol.
    PinShownTwice {
        pin: String,
        instance: SymbolInstanceId,
    },
    /// A device has more than one main symbol.
    MultipleMainSymbols {
        device: String,
        instance: SymbolInstanceId,
    },
    /// A symbol instance refers to a symbol missing from the library.
    UnknownSymbol {
        device: String,
        symbol: String,
        instance: SymbolInstanceId,
    },
    /// An off-sheet wire end has no continuation on another sheet.
    OffSheetWithoutTarget {
        connection: String,
        instance: Option<SymbolInstanceId>,
    },
    /// Both pins of a connection are drawn, but no wire shows the connection.
    ConnectionNotDrawn {
        connection: String,
        instance: SymbolInstanceId,
    },
}

impl SchematicIssue {
    /// The symbol to show when the issue is selected.
    pub fn focus(&self) -> Option<SymbolInstanceId> {
        match self {
            SchematicIssue::PinShownTwice { instance, .. }
            | SchematicIssue::MultipleMainSymbols { instance, .. }
            | SchematicIssue::UnknownSymbol { instance, .. }
            | SchematicIssue::ConnectionNotDrawn { instance, .. } => Some(*instance),
            SchematicIssue::OffSheetWithoutTarget { instance, .. } => *instance,
        }
    }
}

impl Localizable for SchematicIssue {
    fn message(&self) -> Message {
        match self {
            SchematicIssue::PinShownTwice { pin, .. } => {
                Message::new("issue-pin-shown-twice").arg("pin", pin.as_str())
            }
            SchematicIssue::MultipleMainSymbols { device, .. } => {
                Message::new("issue-multiple-main-symbols").arg("device", device.as_str())
            }
            SchematicIssue::UnknownSymbol { device, symbol, .. } => {
                Message::new("issue-unknown-symbol")
                    .arg("device", device.as_str())
                    .arg("symbol", symbol.as_str())
            }
            SchematicIssue::OffSheetWithoutTarget { connection, .. } => {
                Message::new("issue-off-sheet-without-target")
                    .arg("connection", connection.as_str())
            }
            SchematicIssue::ConnectionNotDrawn { connection, .. } => {
                Message::new("issue-connection-not-drawn").arg("connection", connection.as_str())
            }
        }
    }
}

/// A connection whose pins are both drawn but which has no wire.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Undrawn {
    pub connection: ConnectionId,
    pub from: (SymbolInstanceId, u32),
    pub to: (SymbolInstanceId, u32),
}

fn shown_pins(model: &Model) -> HashMap<PinId, (SymbolInstanceId, u32)> {
    let mut shown = HashMap::new();
    for i in model.symbol_instances.values() {
        for (index, pin) in i.pins.iter().enumerate() {
            if let Some(pin) = pin {
                shown.entry(*pin).or_insert((i.id, index as u32));
            }
        }
    }
    shown
}

pub fn undrawn_connections(model: &Model) -> Vec<Undrawn> {
    let shown = shown_pins(model);
    let drawn: HashSet<ConnectionId> = model.wires.values().map(|w| w.connection).collect();
    model
        .connections
        .values()
        .filter(|c| !drawn.contains(&c.id))
        .filter_map(|c| {
            Some(Undrawn {
                connection: c.id,
                from: *shown.get(&c.from)?,
                to: *shown.get(&c.to)?,
            })
        })
        .collect()
}

fn connection_text(model: &Model, id: ConnectionId) -> String {
    let pin = |id| {
        model
            .pins
            .get(&id)
            .map(|p| designation::pin(model, p))
            .unwrap_or_default()
    };
    model
        .connections
        .get(&id)
        .map(|c| format!("{} – {}", pin(c.from), pin(c.to)))
        .unwrap_or_default()
}

pub fn run(model: &Model) -> Vec<SchematicIssue> {
    let mut issues = Vec::new();
    let device_name = |id| {
        model
            .devices
            .get(&id)
            .map(|d| designation::device(model, d))
            .unwrap_or_default()
    };

    let mut shown: HashMap<PinId, Vec<SymbolInstanceId>> = HashMap::new();
    for i in model.symbol_instances.values() {
        for pin in i.pins.iter().flatten() {
            shown.entry(*pin).or_default().push(i.id);
        }
    }
    let mut twice: Vec<(String, SymbolInstanceId)> = shown
        .into_iter()
        .filter(|(_, at)| at.len() > 1)
        .filter_map(|(p, at)| {
            model
                .pins
                .get(&p)
                .map(|p| (designation::pin(model, p), at[1]))
        })
        .collect();
    twice.sort();
    issues.extend(
        twice
            .into_iter()
            .map(|(pin, instance)| SchematicIssue::PinShownTwice { pin, instance }),
    );

    let mut mains: HashMap<_, Vec<SymbolInstanceId>> = HashMap::new();
    for i in model.symbol_instances.values() {
        if i.role == SymbolRole::Main {
            mains.entry(i.device).or_default().push(i.id);
        }
        if symbol_of(model, i).is_none() {
            issues.push(SchematicIssue::UnknownSymbol {
                device: device_name(i.device),
                symbol: i.symbol.clone(),
                instance: i.id,
            });
        }
    }
    let mut multiple: Vec<(String, SymbolInstanceId)> = mains
        .into_iter()
        .filter(|(_, at)| at.len() > 1)
        .map(|(d, at)| (device_name(d), at[1]))
        .collect();
    multiple.sort();
    issues.extend(
        multiple
            .into_iter()
            .map(|(device, instance)| SchematicIssue::MultipleMainSymbols { device, instance }),
    );

    for wire in model.wires.values() {
        let off_sheet = wire
            .ends()
            .iter()
            .any(|e| matches!(e, WireEnd::OffSheet { .. }));
        if off_sheet && crate::xref::off_sheet_target(model, wire).is_none() {
            let instance = wire.ends().iter().find_map(|e| match e {
                WireEnd::Pin { instance, .. } => Some(*instance),
                WireEnd::OffSheet { .. } => None,
            });
            issues.push(SchematicIssue::OffSheetWithoutTarget {
                connection: connection_text(model, wire.connection),
                instance,
            });
        }
    }

    issues.extend(undrawn_connections(model).into_iter().map(|u| {
        SchematicIssue::ConnectionNotDrawn {
            connection: connection_text(model, u.connection),
            instance: u.from.0,
        }
    }));
    issues
}
