//! Cable diagrams: per cable, its cores with the pins at both ends.

use std::collections::HashMap;

use ec_i18n::Localizer;
use ec_model::{Connection, CoreId, Model, NodeId, PinId, PinOwner};
use ec_rules::designation::{self, natural_cmp};
use ec_rules::potential;
use ec_schematic::Anchor;
use ec_symbol::Point;

use crate::drawing::{
    ConnectorItem, DataField, Drawing, End, Item, Master, SymbolItem, TextItem, rect,
};
use crate::layout::{Heading, LINE, MUTED, Pager, number};

const X_FROM: f32 = 170.0;
const X_CORE: f32 = 210.0;
const X_TO: f32 = 250.0;
const X_POTENTIAL: f32 = 345.0;
const HALF_WIDTH: f32 = 15.0;
const HEADING: f32 = 9.0;
const ROW: f32 = 7.0;
const GAP: f32 = 7.0;

fn core_master() -> Master {
    Master {
        name: String::new(),
        polylines: vec![rect(
            Point::new(-HALF_WIDTH, -2.5),
            Point::new(HALF_WIDTH, 2.5),
        )],
        circles: Vec::new(),
        connections: vec![Point::new(-HALF_WIDTH, 0.0), Point::new(HALF_WIDTH, 0.0)],
        color: LINE,
        line_width: 0.35,
    }
}

/// The location of the device or terminal strip owning a pin.
fn location(model: &Model, pin: PinId) -> Option<NodeId> {
    match model.pins.get(&pin)?.owner {
        PinOwner::Device(d) => model.devices.get(&d)?.placement.location,
        PinOwner::Terminal(t) => {
            let strip = model.terminals.get(&t)?.strip;
            model.strips.get(&strip)?.placement.location
        }
    }
}

fn pin_name(model: &Model, pin: PinId) -> String {
    model
        .pins
        .get(&pin)
        .map(|p| designation::pin(model, p))
        .unwrap_or_default()
}

/// Adds the pages with all cables.
pub fn add_cable_diagrams(model: &Model, drawing: &mut Drawing, l: &Localizer) {
    if model.cables.is_empty() {
        return;
    }
    let master = drawing.master(&l.text("visio-master-core"), core_master);
    let labels = potential::labels(model);
    let carried: HashMap<CoreId, &Connection> = model
        .connections
        .values()
        .filter_map(|c| c.core.map(|k| (k, c)))
        .collect();
    let headings = [
        (X_FROM, "visio-col-from", Anchor::RightCenter),
        (X_CORE, "visio-col-core", Anchor::Center),
        (X_TO, "visio-col-to", Anchor::LeftCenter),
        (X_POTENTIAL, "visio-col-potential", Anchor::LeftCenter),
    ]
    .into_iter()
    .map(|(x, id, anchor)| Heading {
        x,
        text: l.text(id),
        anchor,
    })
    .collect();
    let project = l.tr(
        "visio-project",
        &[
            ("code", model.project.code.as_str().into()),
            ("name", model.project.name.as_str().into()),
        ],
    );
    let mut pager = Pager::new(l.text("visio-page-cables"), project, headings);
    let mut cables: Vec<_> = model
        .cables
        .values()
        .map(|c| (designation::cable(model, c), c))
        .collect();
    cables.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    let field = |name, label: &str, value: String| DataField {
        name,
        label: l.text(label),
        value,
    };
    for (cable_name, cable) in cables {
        let cores: Vec<_> = model.cores_of(cable.id).collect();
        pager.reserve(HEADING + cores.len().max(1) as f32 * ROW);
        let cable_type = cable.cable_type.and_then(|t| model.cable_types.get(&t));
        let mut heading = vec![cable_name.clone()];
        heading.extend(cable_type.map(|t| t.name.clone()));
        heading.extend(
            cable
                .length_m
                .map(|m| l.tr("visio-length", &[("length", number(m).into())])),
        );
        if cable_type.is_some_and(|t| t.shielded) {
            heading.push(l.text("visio-shielded"));
        }
        let y = pager.y;
        pager.push(Item::Text(TextItem::new(
            Point::new(20.0, y),
            3.5,
            heading.join("   "),
            Anchor::LeftCenter,
        )));
        // Side A (left) is the cable's location, else that of the first connected pin.
        let side_a = cable.placement.location.or_else(|| {
            cores
                .iter()
                .find_map(|k| carried.get(&k.id))
                .and_then(|c| location(model, c.from))
        });
        for (i, core) in cores.iter().enumerate() {
            let yc = y + HEADING + i as f32 * ROW;
            let connection = carried.get(&core.id);
            let (from, to) = match connection {
                Some(c) if side_a.is_some() && location(model, c.from) != side_a => {
                    (Some(c.to), Some(c.from))
                }
                Some(c) => (Some(c.from), Some(c.to)),
                None => (None, None),
            };
            let from_name = from.map(|p| pin_name(model, p)).unwrap_or_default();
            let to_name = to.map(|p| pin_name(model, p)).unwrap_or_default();
            let potential = from
                .and_then(|p| labels.of_pin(p))
                .unwrap_or_default()
                .to_owned();
            let key = pager.key();
            pager.push(Item::Symbol(SymbolItem {
                key,
                master,
                position: Point::new(X_CORE, yc),
                rotation: 0,
                data: vec![
                    field("Cable", "visio-data-cable", cable_name.clone()),
                    field("Core", "visio-data-core", core.name.clone()),
                    field("From", "visio-data-from", from_name.clone()),
                    field("To", "visio-data-to", to_name.clone()),
                    field("Potential", "visio-data-potential", potential.clone()),
                ],
                texts: vec![TextItem::new(
                    Point::new(X_CORE, yc),
                    2.5,
                    core.name.as_str(),
                    Anchor::Center,
                )],
            }));
            if connection.is_none() {
                continue;
            }
            let label = pager.key();
            pager.push(Item::Text(
                TextItem::new(Point::new(X_FROM, yc), 2.5, from_name, Anchor::RightCenter)
                    .key(label),
            ));
            pager.push(Item::Connector(ConnectorItem {
                from: End::Glued {
                    key: label,
                    index: 0,
                },
                to: End::Glued { key, index: 0 },
                path: vec![Point::new(X_FROM, yc), Point::new(X_CORE - HALF_WIDTH, yc)],
                color: LINE,
                line_width: 0.25,
            }));
            let label = pager.key();
            pager.push(Item::Text(
                TextItem::new(Point::new(X_TO, yc), 2.5, to_name, Anchor::LeftCenter).key(label),
            ));
            pager.push(Item::Connector(ConnectorItem {
                from: End::Glued { key, index: 1 },
                to: End::Glued {
                    key: label,
                    index: 0,
                },
                path: vec![Point::new(X_CORE + HALF_WIDTH, yc), Point::new(X_TO, yc)],
                color: LINE,
                line_width: 0.25,
            }));
            if !potential.is_empty() {
                pager.push(Item::Text(
                    TextItem::new(
                        Point::new(X_POTENTIAL, yc),
                        2.5,
                        potential,
                        Anchor::LeftCenter,
                    )
                    .color(MUTED),
                ));
            }
        }
        pager.y = y + HEADING + cores.len().max(1) as f32 * ROW + GAP;
    }
    drawing.pages.extend(pager.finish());
}
