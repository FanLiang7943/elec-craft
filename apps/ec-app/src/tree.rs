//! Structure tree: function (=), location (+) and product (-) aspects.

use std::collections::HashMap;

use eframe::egui::{self, CollapsingHeader, Ui};

use ec_i18n::Localizer;
use ec_model::{Aspect, Model, NodeId};
use ec_rules::designation;

pub fn ui(ui: &mut Ui, model: &Model, device_counts: &HashMap<NodeId, usize>, l: &Localizer) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.heading(format!("{} – {}", model.project.code, model.project.name));
        for aspect in Aspect::ALL {
            let title = l.text(&format!("tree-aspect-{}", aspect.key()));
            CollapsingHeader::new(title)
                .id_salt(aspect.key())
                .default_open(aspect != Aspect::Product)
                .show(ui, |ui| {
                    let roots = model.child_nodes(None, aspect);
                    if roots.is_empty() {
                        ui.weak(l.text("tree-empty"));
                    }
                    for node in roots {
                        node_ui(ui, model, node.id, device_counts, l);
                    }
                });
        }
    });
}

fn node_ui(
    ui: &mut Ui,
    model: &Model,
    id: NodeId,
    device_counts: &HashMap<NodeId, usize>,
    l: &Localizer,
) {
    let node = &model.nodes[&id];
    let count = device_counts.get(&id).copied().unwrap_or(0);
    let label = format!(
        "{}  {}  {}",
        designation::node(model, id),
        node.description,
        l.tr("tree-device-count", &[("count", count.into())])
    );
    let children = model.child_nodes(Some(id), node.aspect);
    if children.is_empty() {
        ui.label(label);
    } else {
        CollapsingHeader::new(label).id_salt(id).show(ui, |ui| {
            for child in children {
                node_ui(ui, model, child.id, device_counts, l);
            }
        });
    }
}
