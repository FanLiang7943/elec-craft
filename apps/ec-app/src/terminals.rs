//! Terminals panel: terminal strips and their terminals.

use eframe::egui::{self, Align, Layout, Sense, Ui};
use egui_extras::{Column, TableBuilder};

use ec_command::Command;
use ec_i18n::Localizer;
use ec_model::{ConnectionId, Model, ObjectKind, ObjectRef, Pin, PinOwner, StripId, TerminalId};
use ec_rules::{allocation, designation, potential};

use crate::dialogs::NewKind;
use crate::widgets::{self, EditResult, InlineEdit};

const ROW_HEIGHT: f32 = 22.0;

/// Cached values of one terminal row.
struct TerminalRow {
    id: TerminalId,
    name: String,
    bridge: Option<u32>,
    external: String,
    internal: String,
    potential: String,
}

fn build_rows(model: &Model, strip: StripId) -> Vec<TerminalRow> {
    let labels = potential::labels(model);
    model
        .terminals_of(strip)
        .into_iter()
        .map(|t| {
            let mut pins: Vec<&Pin> = model.pins_of(PinOwner::Terminal(t.id)).collect();
            pins.sort_by(|a, b| designation::natural_cmp(&a.name, &b.name));
            let targets = |pins: &[&Pin]| {
                let mut out: Vec<String> = pins
                    .iter()
                    .flat_map(|p| {
                        model.connections_of(p.id).map(|c| {
                            let other = if c.from == p.id { c.to } else { c.from };
                            let core = c
                                .core
                                .and_then(|k| model.cores.get(&k))
                                .map(|k| format!(" ({})", designation::core(model, k)))
                                .unwrap_or_default();
                            format!("{}{core}", designation::pin(model, &model.pins[&other]))
                        })
                    })
                    .collect();
                out.sort_by(|a, b| designation::natural_cmp(a, b));
                out.join(", ")
            };
            let split = pins.len().min(1);
            TerminalRow {
                id: t.id,
                name: t.name.clone(),
                bridge: t.bridge,
                external: targets(&pins[..split]),
                internal: targets(&pins[split..]),
                potential: pins
                    .iter()
                    .find_map(|p| labels.of_pin(p.id))
                    .unwrap_or_default()
                    .to_owned(),
            }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Bridge,
}

pub struct TerminalsPanel {
    strip: Option<StripId>,
    selected: Option<TerminalId>,
    /// A "new object" dialog requested by the panel.
    pub request: Option<NewKind>,
    add_count: u32,
    /// Rows and allocation candidates of a strip at a model version.
    rows: Option<(u64, StripId, Vec<TerminalRow>, Vec<ConnectionId>)>,
    editing: Option<InlineEdit<(TerminalId, Field)>>,
}

impl Default for TerminalsPanel {
    fn default() -> Self {
        Self {
            strip: None,
            selected: None,
            request: None,
            add_count: 10,
            rows: None,
            editing: None,
        }
    }
}

impl TerminalsPanel {
    pub fn strip(&self) -> Option<StripId> {
        self.strip
    }

    pub fn select(&mut self, strip: StripId) {
        self.strip = Some(strip);
        self.selected = None;
        self.editing = None;
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        model: &Model,
        version: u64,
        l: &Localizer,
    ) -> Option<Command> {
        if self.strip.is_some_and(|s| !model.strips.contains_key(&s)) {
            self.strip = None;
        }
        if self
            .selected
            .is_some_and(|t| !model.terminals.contains_key(&t))
        {
            self.selected = None;
        }
        let mut command = None;
        egui::Panel::left("terminal-strips")
            .resizable(true)
            .default_size(220.0)
            .show(ui, |ui| self.strips_ui(ui, model, l));
        egui::CentralPanel::default().show(ui, |ui| {
            let Some(strip) = self.strip else {
                ui.centered_and_justified(|ui| ui.weak(l.text("terminals-choose")));
                return;
            };
            if let Some(c) = self.strip_ui(ui, model, strip, version, l) {
                command = Some(c);
            }
        });
        command
    }

    fn strips_ui(&mut self, ui: &mut Ui, model: &Model, l: &Localizer) {
        if ui.button(l.text("terminals-add-strip")).clicked() {
            self.request = Some(NewKind::Strip);
        }
        ui.separator();
        let mut strips: Vec<(String, StripId, usize)> = model
            .strips
            .values()
            .map(|s| {
                (
                    designation::strip(model, s),
                    s.id,
                    model.terminals.values().filter(|t| t.strip == s.id).count(),
                )
            })
            .collect();
        strips.sort_by(|a, b| designation::natural_cmp(&a.0, &b.0));
        if strips.is_empty() {
            ui.weak(l.text("terminals-no-strips"));
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (name, id, count) in strips {
                let text = l.tr(
                    "terminals-strip-entry",
                    &[("strip", name.into()), ("count", count.into())],
                );
                if ui.selectable_label(self.strip == Some(id), text).clicked() {
                    self.select(id);
                }
            }
        });
    }

    fn strip_ui(
        &mut self,
        ui: &mut Ui,
        model: &Model,
        strip: StripId,
        version: u64,
        l: &Localizer,
    ) -> Option<Command> {
        let mut command = None;
        if self
            .rows
            .as_ref()
            .is_none_or(|(v, s, _, _)| *v != version || *s != strip)
        {
            self.rows = Some((
                version,
                strip,
                build_rows(model, strip),
                allocation::candidates(model, strip),
            ));
        }
        let candidates = self
            .rows
            .as_ref()
            .map(|(_, _, _, c)| c.clone())
            .unwrap_or_default();
        let selected = self.selected;
        let position = selected
            .and_then(|t| model.terminals_of(strip).iter().position(|x| x.id == t))
            .map(|p| p as u32 + 1);
        let count = model.terminals_of(strip).len() as u32;
        ui.horizontal(|ui| {
            ui.strong(designation::strip(model, &model.strips[&strip]));
            ui.separator();
            ui.add(egui::DragValue::new(&mut self.add_count).range(1..=100));
            if ui.button(l.text("terminals-add")).clicked() {
                command = Some(Command::AddTerminals {
                    strip,
                    count: self.add_count,
                });
            }
            if ui.button(l.text("terminals-renumber")).clicked() {
                command = Some(Command::RenumberTerminals { strip, start: 1 });
            }
            if ui
                .add_enabled(
                    !candidates.is_empty(),
                    egui::Button::new(
                        l.tr("terminals-allocate", &[("count", candidates.len().into())]),
                    ),
                )
                .on_hover_text(l.text("terminals-allocate-hint"))
                .clicked()
            {
                command = Some(Command::AllocateTerminals {
                    strip,
                    connections: candidates.clone(),
                });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                widgets::help(ui, l.text("terminals-hint"));
                if ui.button(l.text("terminals-delete-strip")).clicked() {
                    command = Some(Command::Delete {
                        target: ObjectRef::new(ObjectKind::Strip, strip.as_uuid()),
                    });
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(l.text("terminals-selected"));
            if ui
                .add_enabled(
                    position.is_some_and(|p| p > 1),
                    egui::Button::new(l.text("terminals-move-up")),
                )
                .clicked()
                && let (Some(terminal), Some(p)) = (selected, position)
            {
                command = Some(Command::MoveTerminal {
                    terminal,
                    position: p - 1,
                });
            }
            if ui
                .add_enabled(
                    position.is_some_and(|p| p < count),
                    egui::Button::new(l.text("terminals-move-down")),
                )
                .clicked()
                && let (Some(terminal), Some(p)) = (selected, position)
            {
                command = Some(Command::MoveTerminal {
                    terminal,
                    position: p + 1,
                });
            }
            if ui
                .add_enabled(
                    selected.is_some(),
                    egui::Button::new(l.text("terminals-delete-terminal")),
                )
                .clicked()
                && let Some(terminal) = selected
            {
                command = Some(Command::Delete {
                    target: ObjectRef::new(ObjectKind::Terminal, terminal.as_uuid()),
                });
            }
        });

        let Some((_, _, rows, _)) = self.rows.as_ref() else {
            return command;
        };
        let selected = self.selected;
        let mut editing = self.editing.take();
        let mut clicked = None;
        let mut start_edit = None;
        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::initial(40.0).at_least(30.0))
            .column(Column::initial(80.0).at_least(50.0))
            .column(Column::initial(60.0).at_least(40.0))
            .column(Column::initial(220.0).at_least(80.0))
            .column(Column::initial(220.0).at_least(80.0))
            .column(Column::remainder().at_least(60.0))
            .min_scrolled_height(0.0)
            .header(ROW_HEIGHT, |mut header| {
                for id in [
                    "terminals-col-position",
                    "terminals-col-terminal",
                    "terminals-col-bridge",
                    "terminals-col-external",
                    "terminals-col-internal",
                    "terminals-col-potential",
                ] {
                    header.col(|ui| {
                        ui.strong(l.text(id));
                    });
                }
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, rows.len(), |mut row| {
                    let index = row.index();
                    let data = &rows[index];
                    row.set_selected(selected == Some(data.id));
                    row.col(|ui| {
                        ui.label((index + 1).to_string());
                    });
                    let mut cell =
                        |row: &mut egui_extras::TableRow<'_, '_>, field: Field, text: String| {
                            let (_, response) = row.col(|ui| {
                                match editing.as_mut().filter(|e| e.key == (data.id, field)) {
                                    Some(edit) => match edit.show(ui) {
                                        EditResult::Pending => {}
                                        EditResult::Cancel => editing = None,
                                        EditResult::Commit(value) => {
                                            editing = None;
                                            command = commit(model, data.id, field, &value);
                                        }
                                    },
                                    None => {
                                        ui.label(&text);
                                    }
                                }
                            });
                            if response.double_clicked() {
                                start_edit = Some(InlineEdit::new((data.id, field), text));
                            }
                            response.clicked()
                        };
                    let mut hit = cell(&mut row, Field::Name, data.name.clone());
                    hit |= cell(
                        &mut row,
                        Field::Bridge,
                        data.bridge.map(|b| b.to_string()).unwrap_or_default(),
                    );
                    for text in [&data.external, &data.internal, &data.potential] {
                        row.col(|ui| {
                            ui.add(egui::Label::new(text.as_str()).truncate());
                        });
                    }
                    if hit || row.response().clicked() {
                        clicked = Some(data.id);
                    }
                });
            });
        self.editing = start_edit.or(editing);
        if let Some(terminal) = clicked {
            self.selected = Some(terminal);
        }
        command
    }
}

/// The command for a confirmed inline edit, if the value changed.
fn commit(model: &Model, terminal: TerminalId, field: Field, value: &str) -> Option<Command> {
    let t = model.terminals.get(&terminal)?;
    match field {
        Field::Name => (value != t.name).then(|| Command::RenameTerminal {
            terminal,
            name: value.to_owned(),
        }),
        Field::Bridge => {
            let bridge = if value.is_empty() {
                None
            } else {
                Some(value.parse::<u32>().ok()?)
            };
            (bridge != t.bridge).then_some(Command::SetBridge { terminal, bridge })
        }
    }
}
