//! Terminal diagrams: per terminal strip, the terminals with their external
//! targets on the left and internal targets on the right.

use ec_i18n::Localizer;
use ec_model::{Model, Pin, PinOwner};
use ec_rules::designation::{self, natural_cmp};
use ec_rules::potential;
use ec_schematic::Anchor;
use ec_symbol::Point;

use crate::drawing::{
    ConnectorItem, DataField, Drawing, End, Item, Master, SymbolItem, TextItem, rect,
};
use crate::layout::{Heading, LINE, MUTED, Pager};

const X_BRIDGE: f32 = 30.0;
const X_EXTERNAL: f32 = 150.0;
const X_TERMINAL: f32 = 210.0;
const X_INTERNAL: f32 = 270.0;
const X_POTENTIAL: f32 = 360.0;
const HALF_WIDTH: f32 = 6.0;
const ROW: f32 = 8.0;
/// Spacing of further targets on the same side of a terminal.
const SUB_ROW: f32 = 5.0;

fn terminal_master() -> Master {
    Master {
        name: String::new(),
        polylines: vec![rect(
            Point::new(-HALF_WIDTH, -3.0),
            Point::new(HALF_WIDTH, 3.0),
        )],
        circles: Vec::new(),
        connections: vec![Point::new(-HALF_WIDTH, 0.0), Point::new(HALF_WIDTH, 0.0)],
        color: LINE,
        line_width: 0.35,
    }
}

/// Targets and cores of the connections at `pins`, sorted by target.
fn targets(model: &Model, pins: &[&Pin]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = pins
        .iter()
        .flat_map(|pin| {
            model.connections_of(pin.id).map(|c| {
                let other = if c.from == pin.id { c.to } else { c.from };
                let target = model
                    .pins
                    .get(&other)
                    .map(|p| designation::pin(model, p))
                    .unwrap_or_default();
                let core = c
                    .core
                    .and_then(|k| model.cores.get(&k))
                    .map(|k| designation::core(model, k))
                    .unwrap_or_default();
                (target, core)
            })
        })
        .collect();
    out.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    out
}

/// Adds the pages of all terminal strips.
pub fn add_terminal_diagrams(model: &Model, drawing: &mut Drawing, l: &Localizer) {
    let master = drawing.master(&l.text("visio-master-terminal"), terminal_master);
    let labels = potential::labels(model);
    let project = l.tr(
        "visio-project",
        &[
            ("code", model.project.code.as_str().into()),
            ("name", model.project.name.as_str().into()),
        ],
    );
    let mut strips: Vec<_> = model
        .strips
        .values()
        .map(|s| (designation::strip(model, s), s))
        .collect();
    strips.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    let field = |name, label: &str, value: String| DataField {
        name,
        label: l.text(label),
        value,
    };
    for (strip_name, strip) in strips {
        let mut title = l.tr(
            "visio-page-terminals",
            &[("strip", strip_name.as_str().into())],
        );
        if !strip.description.is_empty() {
            title = format!("{title}  {}", strip.description);
        }
        let headings = [
            (X_BRIDGE, "visio-col-bridge", Anchor::Center),
            (X_EXTERNAL, "visio-col-external", Anchor::RightCenter),
            (X_TERMINAL, "visio-col-terminal", Anchor::Center),
            (X_INTERNAL, "visio-col-internal", Anchor::LeftCenter),
            (X_POTENTIAL, "visio-col-potential", Anchor::LeftCenter),
        ]
        .into_iter()
        .map(|(x, id, anchor)| Heading {
            x,
            text: l.text(id),
            anchor,
        })
        .collect();
        let mut pager = Pager::new(title, project.clone(), headings);
        for terminal in model.terminals_of(strip.id) {
            let mut pins: Vec<&Pin> = model.pins_of(PinOwner::Terminal(terminal.id)).collect();
            pins.sort_by(|a, b| natural_cmp(&a.name, &b.name));
            // The first pin is the external side, the others the internal side.
            let split = pins.len().min(1);
            let external = targets(model, &pins[..split]);
            let internal = targets(model, &pins[split..]);
            let potential = pins
                .iter()
                .find_map(|p| labels.of_pin(p.id))
                .unwrap_or_default()
                .to_owned();
            let rows = external.len().max(internal.len()).max(1);
            pager.reserve(ROW + (rows - 1) as f32 * SUB_ROW);
            let y = pager.y;
            let key = pager.key();
            let join = |items: &[(String, String)]| {
                items
                    .iter()
                    .map(|(t, _)| t.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            pager.push(Item::Symbol(SymbolItem {
                key,
                master,
                position: Point::new(X_TERMINAL, y),
                rotation: 0,
                data: vec![
                    field("Strip", "visio-data-strip", strip_name.clone()),
                    field("Terminal", "visio-data-terminal", terminal.name.clone()),
                    field(
                        "Bridge",
                        "visio-data-bridge",
                        terminal.bridge.map(|b| b.to_string()).unwrap_or_default(),
                    ),
                    field("Potential", "visio-data-potential", potential.clone()),
                    field("External", "visio-data-external", join(&external)),
                    field("Internal", "visio-data-internal", join(&internal)),
                ],
                texts: vec![TextItem::new(
                    Point::new(X_TERMINAL, y),
                    2.5,
                    terminal.name.as_str(),
                    Anchor::Center,
                )],
            }));
            if let Some(bridge) = terminal.bridge {
                pager.push(Item::Text(TextItem::new(
                    Point::new(X_BRIDGE, y),
                    2.5,
                    bridge.to_string(),
                    Anchor::Center,
                )));
            }
            if !potential.is_empty() {
                pager.push(Item::Text(
                    TextItem::new(
                        Point::new(X_POTENTIAL, y),
                        2.5,
                        potential,
                        Anchor::LeftCenter,
                    )
                    .color(MUTED),
                ));
            }
            let left = X_TERMINAL - HALF_WIDTH;
            let right = X_TERMINAL + HALF_WIDTH;
            for (i, (target, core)) in external.iter().enumerate() {
                let yi = y + i as f32 * SUB_ROW;
                let label = pager.key();
                pager.push(Item::Text(
                    TextItem::new(
                        Point::new(X_EXTERNAL, yi),
                        2.5,
                        target.as_str(),
                        Anchor::RightCenter,
                    )
                    .key(label),
                ));
                let mut path = vec![Point::new(X_EXTERNAL, yi)];
                if i > 0 {
                    path.push(Point::new(left - 12.0, yi));
                    path.push(Point::new(left - 12.0, y));
                }
                path.push(Point::new(left, y));
                pager.push(Item::Connector(ConnectorItem {
                    from: End::Glued {
                        key: label,
                        index: 0,
                    },
                    to: End::Glued { key, index: 0 },
                    path,
                    color: LINE,
                    line_width: 0.25,
                }));
                if !core.is_empty() {
                    pager.push(Item::Text(
                        TextItem::new(
                            Point::new((X_EXTERNAL + left - 12.0) / 2.0, yi - 1.7),
                            1.8,
                            core.as_str(),
                            Anchor::Center,
                        )
                        .color(MUTED),
                    ));
                }
            }
            for (i, (target, core)) in internal.iter().enumerate() {
                let yi = y + i as f32 * SUB_ROW;
                let label = pager.key();
                pager.push(Item::Text(
                    TextItem::new(
                        Point::new(X_INTERNAL, yi),
                        2.5,
                        target.as_str(),
                        Anchor::LeftCenter,
                    )
                    .key(label),
                ));
                let mut path = vec![Point::new(right, y)];
                if i > 0 {
                    path.push(Point::new(right + 12.0, y));
                    path.push(Point::new(right + 12.0, yi));
                }
                path.push(Point::new(X_INTERNAL, yi));
                pager.push(Item::Connector(ConnectorItem {
                    from: End::Glued { key, index: 1 },
                    to: End::Glued {
                        key: label,
                        index: 0,
                    },
                    path,
                    color: LINE,
                    line_width: 0.25,
                }));
                if !core.is_empty() {
                    pager.push(Item::Text(
                        TextItem::new(
                            Point::new((right + 12.0 + X_INTERNAL) / 2.0, yi - 1.7),
                            1.8,
                            core.as_str(),
                            Anchor::Center,
                        )
                        .color(MUTED),
                    ));
                }
            }
            pager.y += ROW + (rows - 1) as f32 * SUB_ROW;
        }
        drawing.pages.extend(pager.finish());
    }
}
