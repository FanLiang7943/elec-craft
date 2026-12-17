//! Resolves user-facing designations to objects.

use ec_core::{Error, Result};
use ec_model::{
    Aspect, CableId, CoreId, DeviceId, Model, NodeId, ObjectKind, ObjectRef, PinId, StripId,
    TerminalId,
};

use crate::designation;

fn not_found(kind: ObjectKind, designation: &str) -> Error {
    Error::NotFound {
        kind: kind.key(),
        id: designation.to_owned(),
    }
}

fn find<'a, T: 'a, I>(
    kind: ObjectKind,
    wanted: &str,
    items: impl Iterator<Item = &'a T>,
    designate: impl Fn(&T) -> String,
    id: impl Fn(&T) -> I,
) -> Result<I> {
    items
        .filter(|item| designate(item) == wanted)
        .map(id)
        .next()
        .ok_or_else(|| not_found(kind, wanted))
}

/// Finds a structure node by its full designation, e.g. `=A1=B2`.
pub fn node(model: &Model, wanted: &str, aspect: Option<Aspect>) -> Result<NodeId> {
    let id = find(
        ObjectKind::Node,
        wanted,
        model.nodes.values(),
        |n| designation::node(model, n.id),
        |n| n.id,
    )?;
    match aspect {
        Some(a) if model.nodes[&id].aspect != a => Err(Error::InvalidValue {
            field: "aspect",
            value: wanted.to_owned(),
        }),
        _ => Ok(id),
    }
}

pub fn device(model: &Model, wanted: &str) -> Result<DeviceId> {
    find(
        ObjectKind::Device,
        wanted,
        model.devices.values(),
        |d| designation::device(model, d),
        |d| d.id,
    )
}

pub fn strip(model: &Model, wanted: &str) -> Result<StripId> {
    find(
        ObjectKind::Strip,
        wanted,
        model.strips.values(),
        |s| designation::strip(model, s),
        |s| s.id,
    )
}

pub fn terminal(model: &Model, wanted: &str) -> Result<TerminalId> {
    find(
        ObjectKind::Terminal,
        wanted,
        model.terminals.values(),
        |t| designation::terminal(model, t),
        |t| t.id,
    )
}

pub fn cable(model: &Model, wanted: &str) -> Result<CableId> {
    find(
        ObjectKind::Cable,
        wanted,
        model.cables.values(),
        |c| designation::cable(model, c),
        |c| c.id,
    )
}

pub fn core(model: &Model, wanted: &str) -> Result<CoreId> {
    find(
        ObjectKind::Core,
        wanted,
        model.cores.values(),
        |c| designation::core(model, c),
        |c| c.id,
    )
}

pub fn pin(model: &Model, wanted: &str) -> Result<PinId> {
    find(
        ObjectKind::Pin,
        wanted,
        model.pins.values(),
        |p| designation::pin(model, p),
        |p| p.id,
    )
}

/// Finds a device, strip, terminal, cable, core or pin by designation.
pub fn any(model: &Model, wanted: &str) -> Result<ObjectRef> {
    let found = [
        device(model, wanted).map(|id| ObjectRef::new(ObjectKind::Device, id.as_uuid())),
        strip(model, wanted).map(|id| ObjectRef::new(ObjectKind::Strip, id.as_uuid())),
        cable(model, wanted).map(|id| ObjectRef::new(ObjectKind::Cable, id.as_uuid())),
        terminal(model, wanted).map(|id| ObjectRef::new(ObjectKind::Terminal, id.as_uuid())),
        core(model, wanted).map(|id| ObjectRef::new(ObjectKind::Core, id.as_uuid())),
        pin(model, wanted).map(|id| ObjectRef::new(ObjectKind::Pin, id.as_uuid())),
        node(model, wanted, None).map(|id| ObjectRef::new(ObjectKind::Node, id.as_uuid())),
    ];
    found
        .into_iter()
        .find_map(Result::ok)
        .ok_or_else(|| Error::NotFound {
            kind: "designation",
            id: wanted.to_owned(),
        })
}
