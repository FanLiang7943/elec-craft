//! Planning of schematic commands.

use serde::{Deserialize, Serialize};

use ec_core::{Error, Result};
use ec_model::{
    Connection, ConnectionId, DeviceId, Model, NodeId, Object, ObjectKind, Pin, PinId, PinOwner,
    Sheet, SheetId, SymbolDef, SymbolDefId, SymbolInstance, SymbolInstanceId, Wire, WireEnd,
    WireId,
};
use ec_symbol::{Shape, Symbol};

use crate::edit::Edit;

/// Length of the stub drawn from a pin to an off-sheet arrow.
const OFF_SHEET_STUB: f32 = 12.0;

/// Pin `index` of a symbol instance.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct PinRef {
    pub instance: SymbolInstanceId,
    pub index: u32,
}

fn not_found(kind: ObjectKind, id: impl ToString) -> Error {
    Error::NotFound {
        kind: kind.key(),
        id: id.to_string(),
    }
}

fn invalid(field: &'static str, value: impl ToString) -> Error {
    Error::InvalidValue {
        field,
        value: value.to_string(),
    }
}

fn require_rotation(rotation: u16) -> Result<()> {
    if matches!(rotation, 0 | 90 | 180 | 270) {
        Ok(())
    } else {
        Err(invalid("value", rotation))
    }
}

fn require_position(x: f32, y: f32) -> Result<()> {
    if x.is_finite() && y.is_finite() {
        Ok(())
    } else {
        Err(invalid("value", format!("{x} {y}")))
    }
}

fn instance(model: &Model, id: SymbolInstanceId) -> Result<&SymbolInstance> {
    model
        .symbol_instances
        .get(&id)
        .ok_or_else(|| not_found(ObjectKind::SymbolInstance, id))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn create_sheet(
    model: &Model,
    id: SheetId,
    number: u32,
    title: &str,
    function: Option<NodeId>,
    width_mm: f32,
    height_mm: f32,
    columns: u32,
) -> Result<Vec<Edit>> {
    if number == 0 {
        return Err(invalid("value", number));
    }
    if model.sheet_by_number(number).is_some() {
        return Err(Error::Duplicate {
            kind: ObjectKind::Sheet.key(),
            value: number.to_string(),
        });
    }
    let valid_size = |v: f32| v.is_finite() && v > 0.0;
    if !valid_size(width_mm) || !valid_size(height_mm) {
        return Err(invalid("value", format!("{width_mm} × {height_mm}")));
    }
    if !(1..=100).contains(&columns) {
        return Err(invalid("value", columns));
    }
    Ok(vec![Edit::Put(Object::Sheet(Sheet {
        id,
        rev: 0,
        number,
        title: title.to_owned(),
        function,
        width_mm,
        height_mm,
        columns,
    }))])
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn place_symbol(
    model: &Model,
    id: SymbolInstanceId,
    sheet: SheetId,
    device: DeviceId,
    symbol: &str,
    x: f32,
    y: f32,
    rotation: u16,
) -> Result<Vec<Edit>> {
    let definition = model
        .symbol(symbol)
        .ok_or_else(|| invalid("symbol", symbol))?;
    if !model.sheets.contains_key(&sheet) {
        return Err(not_found(ObjectKind::Sheet, sheet));
    }
    if !model.devices.contains_key(&device) {
        return Err(not_found(ObjectKind::Device, device));
    }
    require_rotation(rotation)?;
    require_position(x, y)?;
    let plan = ec_schematic::plan_pins(model, device, definition);
    let mut pins = plan.pins;
    let mut edits = Vec::new();
    for (index, name) in plan.new_pins {
        let pin = PinId::generate();
        edits.push(Edit::Put(Object::Pin(Pin {
            id: pin,
            rev: 0,
            owner: PinOwner::Device(device),
            name,
        })));
        pins[index] = Some(pin);
    }
    edits.push(Edit::Put(Object::SymbolInstance(SymbolInstance {
        id,
        rev: 0,
        sheet,
        device,
        symbol: symbol.to_owned(),
        x,
        y,
        rotation,
        role: ec_schematic::role_for(model, device),
        pins,
    })));
    Ok(edits)
}

/// The instance edit plus edits moving the off-sheet stubs of its wires.
fn reposition(model: &Model, changed: SymbolInstance) -> Vec<Edit> {
    let mut edits = vec![Edit::Put(Object::SymbolInstance(changed.clone()))];
    for wire in model
        .wires
        .values()
        .filter(|w| w.touches_instance(changed.id))
    {
        let pin_index = wire.ends().iter().find_map(|e| match e {
            WireEnd::Pin { instance, index } if *instance == changed.id => Some(*index),
            _ => None,
        });
        let Some((p, dir)) = pin_index.and_then(|i| ec_schematic::pin_point(model, &changed, i))
        else {
            continue;
        };
        let v = dir.vector();
        let stub = WireEnd::OffSheet {
            x: p.x + v.x * OFF_SHEET_STUB,
            y: p.y + v.y * OFF_SHEET_STUB,
        };
        let mut w = wire.clone();
        let mut moved = false;
        for end in [&mut w.from, &mut w.to] {
            if matches!(end, WireEnd::OffSheet { .. }) {
                *end = stub;
                moved = true;
            }
        }
        if moved {
            edits.push(Edit::Put(Object::Wire(w)));
        }
    }
    edits
}

pub(crate) fn move_symbol(
    model: &Model,
    id: SymbolInstanceId,
    x: f32,
    y: f32,
) -> Result<Vec<Edit>> {
    require_position(x, y)?;
    let mut i = instance(model, id)?.clone();
    i.x = x;
    i.y = y;
    Ok(reposition(model, i))
}

pub(crate) fn rotate_symbol(
    model: &Model,
    id: SymbolInstanceId,
    rotation: u16,
) -> Result<Vec<Edit>> {
    require_rotation(rotation)?;
    let mut i = instance(model, id)?.clone();
    i.rotation = rotation;
    Ok(reposition(model, i))
}

/// Draws a wire between two symbol pins. The connection between the device
/// pins is reused if it exists, otherwise created. Pins on different sheets
/// are joined by two wires ending in off-sheet arrows.
pub(crate) fn draw_wire(
    model: &Model,
    id: WireId,
    second_id: WireId,
    new_connection: ConnectionId,
    from: PinRef,
    to: PinRef,
) -> Result<Vec<Edit>> {
    let resolve = |r: PinRef| -> Result<(&SymbolInstance, PinId)> {
        let i = instance(model, r.instance)?;
        let pin = i
            .pins
            .get(r.index as usize)
            .copied()
            .flatten()
            .ok_or_else(|| invalid("pin", r.index))?;
        Ok((i, pin))
    };
    let (ia, pa) = resolve(from)?;
    let (ib, pb) = resolve(to)?;
    if pa == pb {
        return Err(invalid("pin", pa));
    }
    let mut edits = Vec::new();
    let connection = match model
        .connections
        .values()
        .find(|c| c.touches(pa) && c.touches(pb))
    {
        Some(c) => {
            let drawn = model
                .wires_of(c.id)
                .any(|w| w.touches_instance(from.instance) || w.touches_instance(to.instance));
            if drawn {
                return Err(Error::Duplicate {
                    kind: ObjectKind::Wire.key(),
                    value: c.id.to_string(),
                });
            }
            c.id
        }
        None => {
            edits.push(Edit::Put(Object::Connection(Connection {
                id: new_connection,
                rev: 0,
                from: pa,
                to: pb,
                core: None,
                cross_section_mm2: None,
                color: None,
                potential_name: None,
            })));
            new_connection
        }
    };
    let end = |r: PinRef| WireEnd::Pin {
        instance: r.instance,
        index: r.index,
    };
    let wire = |id, sheet, from, to| {
        Edit::Put(Object::Wire(Wire {
            id,
            rev: 0,
            sheet,
            connection,
            from,
            to,
            vertices: Vec::new(),
        }))
    };
    if ia.sheet == ib.sheet {
        edits.push(wire(id, ia.sheet, end(from), end(to)));
    } else {
        let stub = |i: &SymbolInstance, r: PinRef| -> Result<WireEnd> {
            let (p, dir) = ec_schematic::pin_point(model, i, r.index)
                .ok_or_else(|| invalid("pin", r.index))?;
            let v = dir.vector();
            Ok(WireEnd::OffSheet {
                x: p.x + v.x * OFF_SHEET_STUB,
                y: p.y + v.y * OFF_SHEET_STUB,
            })
        };
        edits.push(wire(id, ia.sheet, end(from), stub(ia, from)?));
        edits.push(wire(second_id, ib.sheet, end(to), stub(ib, to)?));
    }
    Ok(edits)
}

fn finite(p: ec_symbol::Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn in_use(model: &Model, name: &str) -> bool {
    model.symbol_instances.values().any(|i| i.symbol == name)
}

/// Validates and stores a symbol definition. A symbol used on sheets keeps
/// its name and its number of pins, so placed instances stay valid.
pub(crate) fn save_symbol(model: &Model, id: SymbolDefId, symbol: &Symbol) -> Result<Vec<Edit>> {
    if !ec_rules::designation::is_valid_name(&symbol.name) {
        return Err(invalid("name", &symbol.name));
    }
    let letters = &symbol.letter_code;
    if letters.is_empty() || letters.len() > 3 || !letters.chars().all(|c| c.is_ascii_uppercase()) {
        return Err(invalid("code", letters));
    }
    let mut names = std::collections::BTreeSet::new();
    for pin in &symbol.pins {
        if !ec_rules::designation::is_valid_name(&pin.name) || !finite(pin.position) {
            return Err(invalid("pin", &pin.name));
        }
        if !names.insert(pin.name.as_str()) {
            return Err(Error::Duplicate {
                kind: ObjectKind::Pin.key(),
                value: pin.name.clone(),
            });
        }
    }
    for shape in &symbol.shapes {
        let valid = match shape {
            Shape::Line { from, to } => finite(*from) && finite(*to),
            Shape::Rect { min, max } => finite(*min) && finite(*max),
            Shape::Circle { center, radius } => {
                finite(*center) && radius.is_finite() && *radius > 0.0
            }
        };
        if !valid {
            return Err(invalid("value", &symbol.name));
        }
    }
    if let Some(other) = model.symbol_def_by_name(&symbol.name)
        && other.id != id
    {
        return Err(Error::Duplicate {
            kind: ObjectKind::SymbolDef.key(),
            value: symbol.name.clone(),
        });
    }
    let in_use_error = |name: &str| Error::InUse {
        kind: ObjectKind::SymbolDef.key(),
        id: name.to_owned(),
    };
    if let Some(existing) = model.symbol_defs.get(&id)
        && existing.symbol.name != symbol.name
        && in_use(model, &existing.symbol.name)
    {
        return Err(in_use_error(&existing.symbol.name));
    }
    if in_use(model, &symbol.name)
        && model
            .symbol(&symbol.name)
            .is_some_and(|current| current.pins.len() != symbol.pins.len())
    {
        return Err(in_use_error(&symbol.name));
    }
    Ok(vec![Edit::Put(Object::SymbolDef(SymbolDef {
        id,
        rev: 0,
        symbol: symbol.clone(),
    }))])
}

/// Whether deleting a symbol definition would leave placed instances invalid.
pub(crate) fn symbol_def_in_use(model: &Model, id: SymbolDefId) -> bool {
    let Some(def) = model.symbol_defs.get(&id) else {
        return false;
    };
    let name = &def.symbol.name;
    in_use(model, name)
        && ec_symbol::get(name).is_none_or(|builtin| builtin.pins.len() != def.symbol.pins.len())
}

pub(crate) fn update_sheet(
    model: &Model,
    id: SheetId,
    number: u32,
    title: &str,
    function: Option<NodeId>,
) -> Result<Vec<Edit>> {
    let mut sheet = model
        .sheets
        .get(&id)
        .ok_or_else(|| not_found(ObjectKind::Sheet, id))?
        .clone();
    if number == 0 {
        return Err(invalid("value", number));
    }
    if model
        .sheet_by_number(number)
        .is_some_and(|other| other.id != id)
    {
        return Err(Error::Duplicate {
            kind: ObjectKind::Sheet.key(),
            value: number.to_string(),
        });
    }
    sheet.number = number;
    sheet.title = title.to_owned();
    sheet.function = function;
    Ok(vec![Edit::Put(Object::Sheet(sheet))])
}

pub(crate) fn set_wire_vertices(
    model: &Model,
    id: WireId,
    vertices: &[[f32; 2]],
) -> Result<Vec<Edit>> {
    let mut wire = model
        .wires
        .get(&id)
        .ok_or_else(|| not_found(ObjectKind::Wire, id))?
        .clone();
    if vertices.iter().flatten().any(|v| !v.is_finite()) {
        return Err(invalid("value", format!("{vertices:?}")));
    }
    wire.vertices = vertices.to_vec();
    Ok(vec![Edit::Put(Object::Wire(wire))])
}
