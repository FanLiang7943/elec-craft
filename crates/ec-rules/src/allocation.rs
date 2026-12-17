//! Terminal allocation: routing connections through the terminals of a strip.
//!
//! A connection routed through a terminal is split in two. The end outside
//! the strip's location (the field side) goes to the external pin (the first
//! pin by name) and keeps the cable core; the end in the strip's location goes
//! to the internal pin.

use ec_model::{Connection, ConnectionId, Model, NodeId, PinId, PinOwner, StripId, TerminalId};

use crate::designation::{self, natural_cmp};

fn location_of(model: &Model, pin: PinId) -> Option<Option<NodeId>> {
    match model.pins.get(&pin)?.owner {
        PinOwner::Device(d) => model.devices.get(&d).map(|d| d.placement.location),
        PinOwner::Terminal(_) => None,
    }
}

fn touches_terminal(model: &Model, c: &Connection) -> bool {
    [c.from, c.to].iter().any(|p| {
        model
            .pins
            .get(p)
            .is_some_and(|p| matches!(p.owner, PinOwner::Terminal(_)))
    })
}

/// Whether a connection can be routed through a terminal: both ends are
/// device pins and the connection is not drawn on a sheet.
pub fn routable(model: &Model, connection: &Connection) -> bool {
    !touches_terminal(model, connection) && model.wires_of(connection.id).next().is_none()
}

/// The (external, internal) ends of a connection routed through `strip`.
/// Without a location difference the `from` end is external.
pub fn orient(model: &Model, strip: StripId, connection: &Connection) -> (PinId, PinId) {
    let here = model.strips.get(&strip).and_then(|s| s.placement.location);
    let local = |p| here.is_some() && location_of(model, p) == Some(here);
    if local(connection.from) && !local(connection.to) {
        (connection.to, connection.from)
    } else {
        (connection.from, connection.to)
    }
}

/// Connections that leave the strip's location: one end is a device in the
/// strip's location, the other a device elsewhere. Sorted by the external
/// end, then the internal end.
pub fn candidates(model: &Model, strip: StripId) -> Vec<ConnectionId> {
    let Some(here) = model.strips.get(&strip).and_then(|s| s.placement.location) else {
        return Vec::new();
    };
    let local = |p| location_of(model, p) == Some(Some(here));
    let pin = |p: PinId| {
        model
            .pins
            .get(&p)
            .map(|p| designation::pin(model, p))
            .unwrap_or_default()
    };
    let mut found: Vec<(String, String, ConnectionId)> = model
        .connections
        .values()
        .filter(|c| routable(model, c) && local(c.from) != local(c.to))
        .map(|c| {
            let (external, internal) = orient(model, strip, c);
            (pin(external), pin(internal), c.id)
        })
        .collect();
    found.sort_by(|a, b| natural_cmp(&a.0, &b.0).then_with(|| natural_cmp(&a.1, &b.1)));
    found.into_iter().map(|(_, _, id)| id).collect()
}

/// Terminals of a strip without any connection, in position order.
pub fn free_terminals(model: &Model, strip: StripId) -> Vec<TerminalId> {
    model
        .terminals_of(strip)
        .into_iter()
        .filter(|t| {
            model
                .pins_of(PinOwner::Terminal(t.id))
                .all(|p| model.connections_of(p.id).next().is_none())
        })
        .map(|t| t.id)
        .collect()
}
