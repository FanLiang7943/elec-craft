//! Cross-references: page/column locations, contact images, off-sheet targets.

use std::fmt;

use ec_model::{Model, PinId, Sheet, SymbolInstance, SymbolRole, Wire, WireEnd};

use crate::geometry::{end_point, to_sheet};

/// A position on the schematic as `/page.column`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Location {
    pub sheet: u32,
    pub column: u32,
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "/{}.{}", self.sheet, self.column)
    }
}

/// The 1-based column containing `x`.
pub fn column(sheet: &Sheet, x: f32) -> u32 {
    let columns = sheet.columns.max(1);
    let width = sheet.width_mm / columns as f32;
    ((x / width).floor() as i64 + 1).clamp(1, i64::from(columns)) as u32
}

pub fn location(model: &Model, instance: &SymbolInstance) -> Option<Location> {
    let sheet = model.sheets.get(&instance.sheet)?;
    let origin = to_sheet(instance, ec_symbol::Point::default());
    Some(Location {
        sheet: sheet.number,
        column: column(sheet, origin.x),
    })
}

/// A contact image listed under the main symbol of its device.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ContactRef {
    /// Pin names shown by the image, e.g. `13-14`.
    pub pins: String,
    pub symbol: String,
    pub location: Location,
}

fn pin_names(model: &Model, pins: &[Option<PinId>]) -> String {
    pins.iter()
        .flatten()
        .filter_map(|p| model.pins.get(p))
        .map(|p| p.name.as_str())
        .collect::<Vec<_>>()
        .join("-")
}

/// Auxiliary representations of the device of a main symbol, in page order.
pub fn contact_images(model: &Model, main: &SymbolInstance) -> Vec<ContactRef> {
    let instances: Vec<&SymbolInstance> = model.instances_of(main.device).collect();
    contact_images_among(model, &instances)
}

/// Contact images among `instances`, which are all instances of one device.
pub(crate) fn contact_images_among(
    model: &Model,
    instances: &[&SymbolInstance],
) -> Vec<ContactRef> {
    let mut refs: Vec<ContactRef> = instances
        .iter()
        .filter(|i| i.role == SymbolRole::Auxiliary)
        .filter_map(|i| {
            Some(ContactRef {
                pins: pin_names(model, &i.pins),
                symbol: i.symbol.clone(),
                location: location(model, i)?,
            })
        })
        .collect();
    refs.sort_by(|a, b| a.location.cmp(&b.location).then(a.pins.cmp(&b.pins)));
    refs
}

/// Location of the main symbol of an auxiliary representation's device.
pub fn main_location(model: &Model, auxiliary: &SymbolInstance) -> Option<Location> {
    let main = model.main_instance(auxiliary.device)?;
    location(model, main)
}

/// Where an off-sheet wire continues: the pin end of a wire of the same
/// connection on another sheet.
pub fn off_sheet_target(model: &Model, wire: &Wire) -> Option<Location> {
    model
        .wires_of(wire.connection)
        .filter(|w| w.sheet != wire.sheet)
        .find_map(|w| {
            let end = w
                .ends()
                .into_iter()
                .find(|e| matches!(e, WireEnd::Pin { .. }))?;
            let (p, _) = end_point(model, &end)?;
            let sheet = model.sheets.get(&w.sheet)?;
            Some(Location {
                sheet: sheet.number,
                column: column(sheet, p.x),
            })
        })
}
