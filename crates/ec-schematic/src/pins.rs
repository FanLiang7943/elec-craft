//! Assignment of device pins to the pins of a newly placed symbol.

use std::collections::HashSet;

use ec_model::{DeviceId, Model, PinId, PinOwner, SymbolRole};
use ec_symbol::Symbol;

/// Result of assigning device pins to symbol pins.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PinPlan {
    /// Device pin per symbol pin; `None` where a new pin must be created or
    /// no pin is available.
    pub pins: Vec<Option<PinId>>,
    /// Pins to create on the device: (symbol pin index, pin name).
    pub new_pins: Vec<(usize, String)>,
}

/// Contact symbols name their pins `13`/`14`, `21`/`22`, …: the first digit is
/// the ordinal of the contact, the second its function (IEC 60947-1).
fn is_contact_numbering(symbol: &Symbol) -> bool {
    !symbol.pins.is_empty()
        && symbol.pins.iter().all(|p| {
            let b = p.name.as_bytes();
            b.len() == 2 && b[0] == b'1' && b[1].is_ascii_digit()
        })
}

/// Picks device pins for `symbol`: pins already shown on another symbol are
/// never reused; contact symbols take the next contact ordinal not yet shown
/// (13/14, then 21/22, then 33/34, …); missing pins are created.
pub fn plan_pins(model: &Model, device: DeviceId, symbol: &Symbol) -> PinPlan {
    let shown: HashSet<PinId> = model
        .instances_of(device)
        .flat_map(|i| i.pins.iter().flatten().copied())
        .collect();
    let device_pins: Vec<(&str, PinId)> = model
        .pins_of(PinOwner::Device(device))
        .map(|p| (p.name.as_str(), p.id))
        .collect();
    let find = |name: &str| {
        device_pins
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, id)| *id)
    };

    let names: Vec<String> = if is_contact_numbering(symbol) {
        let used: HashSet<u8> = shown
            .iter()
            .filter_map(|id| model.pins.get(id))
            .filter_map(|p| match p.name.as_bytes() {
                [o, f] if o.is_ascii_digit() && f.is_ascii_digit() => Some(*o),
                _ => None,
            })
            .collect();
        let ordinal = (b'1'..=b'9').find(|o| !used.contains(o)).unwrap_or(b'1');
        symbol
            .pins
            .iter()
            .map(|p| format!("{}{}", ordinal as char, &p.name[1..]))
            .collect()
    } else {
        symbol.pins.iter().map(|p| p.name.clone()).collect()
    };

    let mut plan = PinPlan {
        pins: Vec::with_capacity(names.len()),
        new_pins: Vec::new(),
    };
    for (index, name) in names.into_iter().enumerate() {
        match find(&name) {
            Some(id) if !shown.contains(&id) => plan.pins.push(Some(id)),
            Some(_) => plan.pins.push(None),
            None => {
                plan.pins.push(None);
                plan.new_pins.push((index, name));
            }
        }
    }
    plan
}

/// The first representation of a device is its main symbol.
pub fn role_for(model: &Model, device: DeviceId) -> SymbolRole {
    if model.main_instance(device).is_some() {
        SymbolRole::Auxiliary
    } else {
        SymbolRole::Main
    }
}
