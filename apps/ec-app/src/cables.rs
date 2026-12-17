//! Cables panel: cables, their cores and the connections the cores carry,
//! and cable types.

use std::collections::HashMap;

use eframe::egui::{self, Align, Layout, Ui};
use egui_extras::{Column, TableBuilder};

use ec_command::Command;
use ec_i18n::Localizer;
use ec_model::{CableId, CableTypeId, ConnectionId, CoreId, Model, ObjectKind, ObjectRef};
use ec_rules::{designation, potential};

use crate::dialogs::NewKind;
use crate::widgets;

const ROW_HEIGHT: f32 = 22.0;

struct CableRow {
    id: CableId,
    designation: String,
    cable_type: String,
    used: usize,
    cores: usize,
}

fn build_rows(model: &Model) -> Vec<CableRow> {
    let used: HashMap<CoreId, ConnectionId> = model
        .connections
        .values()
        .filter_map(|c| c.core.map(|k| (k, c.id)))
        .collect();
    let mut rows: Vec<CableRow> = model
        .cables
        .values()
        .map(|c| {
            let cores: Vec<CoreId> = model.cores_of(c.id).map(|k| k.id).collect();
            CableRow {
                id: c.id,
                designation: designation::cable(model, c),
                cable_type: c
                    .cable_type
                    .and_then(|t| model.cable_types.get(&t))
                    .map(|t| t.name.clone())
                    .unwrap_or_default(),
                used: cores.iter().filter(|k| used.contains_key(k)).count(),
                cores: cores.len(),
            }
        })
        .collect();
    rows.sort_by(|a, b| designation::natural_cmp(&a.designation, &b.designation));
    rows
}

pub fn type_combo(
    ui: &mut Ui,
    salt: &str,
    model: &Model,
    value: &mut Option<CableTypeId>,
    l: &Localizer,
) -> bool {
    let name = |t: Option<CableTypeId>| {
        t.and_then(|t| model.cable_types.get(&t))
            .map_or_else(|| l.text("widget-none"), |t| t.name.clone())
    };
    let mut types: Vec<(String, CableTypeId)> = model
        .cable_types
        .values()
        .map(|t| (t.name.clone(), t.id))
        .collect();
    types.sort_by(|a, b| designation::natural_cmp(&a.0, &b.0));
    let before = *value;
    egui::ComboBox::from_id_salt(salt)
        .selected_text(name(*value))
        .width(100.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, name(None));
            for (text, id) in types {
                ui.selectable_value(value, Some(id), text);
            }
        });
    *value != before
}

#[derive(Default)]
pub struct CablesPanel {
    cable: Option<CableId>,
    /// A "new object" dialog requested by the panel.
    pub request: Option<NewKind>,
    rows: Option<(u64, Vec<CableRow>)>,
    /// Length being edited, for the cable and model version it was loaded from.
    length: Option<(CableId, u64, String)>,
    pub message: Option<String>,
}

impl CablesPanel {
    pub fn select(&mut self, cable: CableId) {
        self.cable = Some(cable);
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        model: &Model,
        version: u64,
        l: &Localizer,
    ) -> Option<Command> {
        if self.cable.is_some_and(|c| !model.cables.contains_key(&c)) {
            self.cable = None;
        }
        if self.rows.as_ref().is_none_or(|(v, _)| *v != version) {
            self.rows = Some((version, build_rows(model)));
        }
        let mut command = None;
        egui::Panel::left("cable-list")
            .resizable(true)
            .default_size(260.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("cable-side")
                    .show(ui, |ui| self.list_ui(ui, model, l));
            });
        egui::CentralPanel::default().show(ui, |ui| {
            let Some(cable) = self.cable else {
                ui.centered_and_justified(|ui| ui.weak(l.text("cables-choose")));
                return;
            };
            if let Some(c) = self.cable_ui(ui, model, cable, version, l) {
                command = Some(c);
            }
        });
        command
    }

    fn list_ui(&mut self, ui: &mut Ui, model: &Model, l: &Localizer) {
        ui.horizontal(|ui| {
            if ui.button(l.text("cables-add")).clicked() {
                self.request = Some(NewKind::Cable);
            }
            if ui.button(l.text("cables-type-add")).clicked() {
                self.request = Some(NewKind::CableType);
            }
        });
        ui.separator();
        let rows = self.rows.as_ref().map_or(&[][..], |(_, r)| r.as_slice());
        if rows.is_empty() {
            ui.weak(l.text("cables-none"));
        }
        let mut chosen = None;
        for row in rows {
            let text = l.tr(
                "cables-entry",
                &[
                    ("cable", row.designation.as_str().into()),
                    ("type", row.cable_type.as_str().into()),
                    ("used", row.used.into()),
                    ("cores", row.cores.into()),
                ],
            );
            if ui
                .selectable_label(self.cable == Some(row.id), text)
                .clicked()
            {
                chosen = Some(row.id);
            }
        }
        if chosen.is_some() {
            self.cable = chosen;
        }
        ui.separator();
        egui::CollapsingHeader::new(
            l.tr("cables-types", &[("count", model.cable_types.len().into())]),
        )
        .default_open(true)
        .show(ui, |ui| Self::types_ui(ui, model, l));
    }

    fn types_ui(ui: &mut Ui, model: &Model, l: &Localizer) {
        let mut types: Vec<_> = model.cable_types.values().collect();
        types.sort_by(|a, b| designation::natural_cmp(&a.name, &b.name));
        egui::Grid::new("cable-types").striped(true).show(ui, |ui| {
            for t in types {
                ui.label(&t.name);
                ui.label(t.core_names.join(" "));
                ui.label(
                    t.cross_section_mm2
                        .map(|c| format!("{} mm²", ec_report::format_number(c)))
                        .unwrap_or_default(),
                );
                if t.shielded {
                    ui.label(l.text("cables-shielded"));
                }
                ui.end_row();
            }
        });
    }

    fn cable_ui(
        &mut self,
        ui: &mut Ui,
        model: &Model,
        cable: CableId,
        version: u64,
        l: &Localizer,
    ) -> Option<Command> {
        let mut command = None;
        let c = &model.cables[&cable];
        if self
            .length
            .as_ref()
            .is_none_or(|(id, v, _)| *id != cable || *v != version)
        {
            let text = c.length_m.map(ec_report::format_number).unwrap_or_default();
            self.length = Some((cable, version, text));
        }
        ui.horizontal(|ui| {
            ui.strong(designation::cable(model, c));
            ui.separator();
            ui.label(l.text("cables-type"));
            let mut cable_type = c.cable_type;
            if type_combo(ui, "cable-type", model, &mut cable_type, l) {
                command = Some(Command::UpdateCable {
                    cable,
                    cable_type,
                    length_m: c.length_m,
                });
            }
            ui.label(l.text("cables-length"));
            if let Some((_, _, text)) = self.length.as_mut() {
                let response = ui.add(egui::TextEdit::singleline(text).desired_width(60.0));
                if response.lost_focus() {
                    let trimmed = text.trim().replace(',', ".");
                    let length_m = if trimmed.is_empty() {
                        Some(None)
                    } else {
                        trimmed.parse::<f64>().ok().map(Some)
                    };
                    match length_m {
                        Some(length_m) if length_m != c.length_m => {
                            command = Some(Command::UpdateCable {
                                cable,
                                cable_type: c.cable_type,
                                length_m,
                            });
                        }
                        Some(_) => {}
                        None => {
                            self.message = Some(l.localize(&ec_core::Error::InvalidValue {
                                field: "value",
                                value: text.clone(),
                            }));
                        }
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                widgets::help(ui, l.text("cables-hint"));
                if ui.button(l.text("cables-delete")).clicked() {
                    command = Some(Command::Delete {
                        target: ObjectRef::new(ObjectKind::Cable, cable.as_uuid()),
                    });
                }
            });
        });

        let labels = potential::labels(model);
        let carried: HashMap<CoreId, ConnectionId> = model
            .connections
            .values()
            .filter_map(|c| c.core.map(|k| (k, c.id)))
            .collect();
        let pin = |p| {
            model
                .pins
                .get(&p)
                .map(|p| designation::pin(model, p))
                .unwrap_or_default()
        };
        let cores: Vec<_> = model.cores_of(cable).collect();
        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::initial(60.0).at_least(40.0))
            .column(Column::initial(220.0).at_least(80.0))
            .column(Column::initial(220.0).at_least(80.0))
            .column(Column::initial(100.0).at_least(60.0))
            .column(Column::remainder().at_least(120.0))
            .min_scrolled_height(0.0)
            .header(ROW_HEIGHT, |mut header| {
                for id in [
                    "cables-col-core",
                    "cables-col-from",
                    "cables-col-to",
                    "cables-col-potential",
                    "cables-col-action",
                ] {
                    header.col(|ui| {
                        ui.strong(l.text(id));
                    });
                }
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, cores.len(), |mut row| {
                    let core = cores[row.index()];
                    let connection = carried.get(&core.id).and_then(|c| model.connections.get(c));
                    row.col(|ui| {
                        ui.label(&core.name);
                    });
                    row.col(|ui| {
                        ui.label(connection.map(|c| pin(c.from)).unwrap_or_default());
                    });
                    row.col(|ui| {
                        ui.label(connection.map(|c| pin(c.to)).unwrap_or_default());
                    });
                    row.col(|ui| {
                        ui.label(
                            connection
                                .and_then(|c| labels.of_pin(c.from))
                                .unwrap_or_default(),
                        );
                    });
                    row.col(|ui| match connection {
                        Some(c) => {
                            if ui.small_button(l.text("cables-release")).clicked() {
                                command = Some(Command::AssignCore {
                                    connection: c.id,
                                    core: None,
                                });
                            }
                        }
                        None => {
                            egui::ComboBox::from_id_salt(("assign-core", core.id))
                                .selected_text(l.text("cables-assign"))
                                .width(220.0)
                                .show_ui(ui, |ui| {
                                    let mut free: Vec<(String, ConnectionId)> = model
                                        .connections
                                        .values()
                                        .filter(|c| c.core.is_none())
                                        .map(|c| (format!("{} → {}", pin(c.from), pin(c.to)), c.id))
                                        .collect();
                                    free.sort_by(|a, b| designation::natural_cmp(&a.0, &b.0));
                                    if free.is_empty() {
                                        ui.weak(l.text("cables-no-free-connections"));
                                    }
                                    for (text, id) in free {
                                        if ui.selectable_label(false, text).clicked() {
                                            command = Some(Command::AssignCore {
                                                connection: id,
                                                core: Some(core.id),
                                            });
                                        }
                                    }
                                });
                        }
                    });
                });
            });
        command
    }
}
