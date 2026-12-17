//! Dialogs for creating objects (Insert menu and the "+" buttons of the panels).

use eframe::egui::{self, Context, Key, Ui};

use ec_command::Command;
use ec_i18n::Localizer;
use ec_model::{CableId, CableTypeId, Model, Placement, SheetId, StripId};

use crate::cables::type_combo;
use crate::widgets;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NewKind {
    Sheet,
    Strip,
    Cable,
    CableType,
}

enum Fields {
    Sheet {
        number: u32,
        title: String,
    },
    Strip {
        tag: String,
        placement: Placement,
    },
    Cable {
        tag: String,
        cable_type: Option<CableTypeId>,
        placement: Placement,
        length: String,
    },
    CableType {
        name: String,
        cores: String,
        cross_section: String,
        shielded: bool,
    },
}

pub struct Dialog {
    fields: Fields,
    error: Option<String>,
    focused: bool,
}

pub enum DialogResult {
    Pending,
    Cancel,
    Create(Command),
}

fn invalid(l: &Localizer, field: &'static str, value: &str) -> String {
    l.localize(&ec_core::Error::InvalidValue {
        field,
        value: value.to_owned(),
    })
}

/// Parses an optional decimal number (comma or point); `Err` for invalid input.
fn optional_number(text: &str) -> Result<Option<f64>, ()> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(Some)
        .ok_or(())
}

impl Dialog {
    pub fn new(kind: NewKind, model: &Model, placement: Placement) -> Self {
        let fields = match kind {
            NewKind::Sheet => Fields::Sheet {
                number: model.sheets.values().map(|s| s.number).max().unwrap_or(0) + 1,
                title: String::new(),
            },
            NewKind::Strip => Fields::Strip {
                tag: String::new(),
                placement,
            },
            NewKind::Cable => Fields::Cable {
                tag: String::new(),
                cable_type: None,
                placement,
                length: String::new(),
            },
            NewKind::CableType => Fields::CableType {
                name: String::new(),
                cores: String::new(),
                cross_section: String::new(),
                shielded: false,
            },
        };
        Self {
            fields,
            error: None,
            focused: false,
        }
    }

    fn title_id(&self) -> &'static str {
        match self.fields {
            Fields::Sheet { .. } => "dialog-new-sheet",
            Fields::Strip { .. } => "dialog-new-strip",
            Fields::Cable { .. } => "dialog-new-cable",
            Fields::CableType { .. } => "dialog-new-cable-type",
        }
    }

    /// The creating command, or a message explaining the invalid input.
    fn command(&self, model: &Model, l: &Localizer) -> Result<Command, String> {
        match &self.fields {
            Fields::Sheet { number, title } => Ok(Command::CreateSheet {
                id: SheetId::generate(),
                number: *number,
                title: title.trim().to_owned(),
                function: None,
                width_mm: ec_schematic::A3_WIDTH,
                height_mm: ec_schematic::A3_HEIGHT,
                columns: ec_schematic::DEFAULT_COLUMNS,
            }),
            Fields::Strip { tag, placement } => {
                let tag = tag.trim();
                if tag.is_empty() {
                    return Err(invalid(l, "tag", tag));
                }
                Ok(Command::CreateStrip {
                    id: StripId::generate(),
                    tag: tag.to_owned(),
                    placement: *placement,
                    description: String::new(),
                })
            }
            Fields::Cable {
                tag,
                cable_type,
                placement,
                length,
            } => {
                let tag = tag.trim();
                if tag.is_empty() {
                    return Err(invalid(l, "tag", tag));
                }
                let length_m = optional_number(length).map_err(|()| invalid(l, "value", length))?;
                Ok(Command::CreateCable {
                    id: CableId::generate(),
                    tag: tag.to_owned(),
                    placement: *placement,
                    cable_type: cable_type.filter(|t| model.cable_types.contains_key(t)),
                    length_m,
                })
            }
            Fields::CableType {
                name,
                cores,
                cross_section,
                shielded,
            } => {
                let name = name.trim();
                if name.is_empty() {
                    return Err(invalid(l, "name", name));
                }
                let cross_section_mm2 = optional_number(cross_section)
                    .map_err(|()| invalid(l, "value", cross_section))?;
                Ok(Command::CreateCableType {
                    id: CableTypeId::generate(),
                    name: name.to_owned(),
                    cross_section_mm2,
                    shielded: *shielded,
                    core_names: cores
                        .split([',', ' '])
                        .map(str::trim)
                        .filter(|c| !c.is_empty())
                        .map(str::to_owned)
                        .collect(),
                })
            }
        }
    }

    fn fields_ui(&mut self, ui: &mut Ui, model: &Model, l: &Localizer) {
        let focus = !self.focused;
        self.focused = true;
        let text = |ui: &mut Ui, value: &mut String| {
            let response = ui.add(egui::TextEdit::singleline(value).desired_width(220.0));
            if focus {
                response.request_focus();
            }
        };
        egui::Grid::new("new-object-grid")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| match &mut self.fields {
                Fields::Sheet { number, title } => {
                    ui.label(l.text("dialog-sheet-number"));
                    ui.add(egui::DragValue::new(number).range(1..=9999));
                    ui.end_row();
                    ui.label(l.text("dialog-sheet-title"));
                    text(ui, title);
                    ui.end_row();
                }
                Fields::Strip { tag, placement } => {
                    ui.label(l.text("dialog-tag"));
                    text(ui, tag);
                    ui.end_row();
                    ui.label(l.text("dialog-placement"));
                    ui.horizontal(|ui| {
                        widgets::placement_ui(ui, "strip-placement", model, placement, l)
                    });
                    ui.end_row();
                }
                Fields::Cable {
                    tag,
                    cable_type,
                    placement,
                    length,
                } => {
                    ui.label(l.text("dialog-tag"));
                    text(ui, tag);
                    ui.end_row();
                    ui.label(l.text("cables-type"));
                    type_combo(ui, "cable-type-choice", model, cable_type, l);
                    ui.end_row();
                    ui.label(l.text("cables-length"));
                    ui.add(egui::TextEdit::singleline(length).desired_width(80.0));
                    ui.end_row();
                    ui.label(l.text("dialog-placement"));
                    ui.horizontal(|ui| {
                        widgets::placement_ui(ui, "cable-placement", model, placement, l)
                    });
                    ui.end_row();
                }
                Fields::CableType {
                    name,
                    cores,
                    cross_section,
                    shielded,
                } => {
                    ui.label(l.text("dialog-type-name"));
                    text(ui, name);
                    ui.end_row();
                    ui.label(l.text("dialog-type-cores"));
                    ui.add(
                        egui::TextEdit::singleline(cores)
                            .hint_text(l.text("dialog-type-cores-hint"))
                            .desired_width(220.0),
                    );
                    ui.end_row();
                    ui.label(l.text("dialog-type-cross-section"));
                    ui.add(egui::TextEdit::singleline(cross_section).desired_width(80.0));
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(shielded, l.text("cables-shielded"));
                    ui.end_row();
                }
            });
    }

    pub fn ui(&mut self, ctx: &Context, model: &Model, l: &Localizer) -> DialogResult {
        let mut submit = false;
        let mut cancel = false;
        let response = egui::Modal::new(egui::Id::unique("new-object")).show(ctx, |ui| {
            ui.set_min_width(380.0);
            ui.heading(l.text(self.title_id()));
            ui.add_space(8.0);
            self.fields_ui(ui, model, l);
            if let Some(error) = &self.error {
                ui.add_space(4.0);
                ui.colored_label(egui::Color32::from_rgb(190, 30, 30), error);
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                submit = ui.button(l.text("dialog-create")).clicked()
                    || ui.input(|i| i.key_pressed(Key::Enter));
                cancel = ui.button(l.text("dialog-cancel")).clicked();
            });
        });
        if cancel || response.should_close() {
            return DialogResult::Cancel;
        }
        if !submit {
            return DialogResult::Pending;
        }
        match self.command(model, l) {
            Ok(command) => DialogResult::Create(command),
            Err(message) => {
                self.error = Some(message);
                DialogResult::Pending
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_numbers_accept_comma_and_reject_garbage() {
        assert_eq!(optional_number(""), Ok(None));
        assert_eq!(optional_number(" 2,5 "), Ok(Some(2.5)));
        assert_eq!(optional_number("12"), Ok(Some(12.0)));
        assert_eq!(optional_number("abc"), Err(()));
        assert_eq!(optional_number("-1"), Err(()));
    }
}
