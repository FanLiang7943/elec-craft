//! Small widgets shared by the terminal and cable panels.

use eframe::egui::{self, Key, TextEdit, Ui};

use ec_i18n::Localizer;
use ec_model::{Aspect, Model, NodeId, Placement};
use ec_rules::designation;

/// A small "(?)" marker that shows usage help when hovered.
pub fn help(ui: &mut Ui, text: String) {
    ui.add(egui::Label::new(egui::RichText::new("(?)").weak()).sense(egui::Sense::hover()))
        .on_hover_text(text);
}

/// A combo box choosing a structure node of one aspect (or none).
pub fn node_combo(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    model: &Model,
    aspect: Aspect,
    value: &mut Option<NodeId>,
    l: &Localizer,
) {
    let label = |node: Option<NodeId>| match node {
        Some(n) => designation::node(model, n),
        None => format!("{} {}", aspect.prefix(), l.text("widget-none")),
    };
    let mut nodes: Vec<(String, NodeId)> = model
        .nodes
        .values()
        .filter(|n| n.aspect == aspect)
        .map(|n| (designation::node(model, n.id), n.id))
        .collect();
    nodes.sort_by(|a, b| designation::natural_cmp(&a.0, &b.0));
    egui::ComboBox::from_id_salt(id)
        .selected_text(label(*value))
        .width(90.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, label(None));
            for (text, node) in nodes {
                ui.selectable_value(value, Some(node), text);
            }
        });
}

/// Function and location pickers for a new product object.
pub fn placement_ui(ui: &mut Ui, salt: &str, model: &Model, value: &mut Placement, l: &Localizer) {
    node_combo(
        ui,
        (salt, "function"),
        model,
        Aspect::Function,
        &mut value.function,
        l,
    );
    node_combo(
        ui,
        (salt, "location"),
        model,
        Aspect::Location,
        &mut value.location,
        l,
    );
}

pub enum EditResult {
    Pending,
    Commit(String),
    Cancel,
}

/// An in-place single-line editor: Enter or leaving the field confirms,
/// Escape cancels.
pub struct InlineEdit<K> {
    pub key: K,
    text: String,
    focus_requested: bool,
}

impl<K> InlineEdit<K> {
    pub fn new(key: K, text: String) -> Self {
        Self {
            key,
            text,
            focus_requested: false,
        }
    }

    pub fn show(&mut self, ui: &mut Ui) -> EditResult {
        let response = ui.add(TextEdit::singleline(&mut self.text).desired_width(f32::INFINITY));
        if !self.focus_requested {
            response.request_focus();
            self.focus_requested = true;
        }
        if response.lost_focus() {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                EditResult::Cancel
            } else {
                EditResult::Commit(self.text.trim().to_owned())
            }
        } else {
            EditResult::Pending
        }
    }
}
