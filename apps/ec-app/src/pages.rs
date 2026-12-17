//! Pages panel: the sheets of the project. Right-click a sheet to edit or
//! delete it.

use std::collections::HashMap;

use eframe::egui::{self, Ui};

use ec_command::Command;
use ec_i18n::Localizer;
use ec_model::{Model, ObjectKind, ObjectRef, SheetId};

use crate::widgets;

pub enum PagesEvent {
    Open(SheetId),
    Execute(Command),
    /// Open the "new sheet" dialog.
    New,
}

struct Editing {
    sheet: SheetId,
    number: u32,
    title: String,
}

#[derive(Default)]
pub struct PagesState {
    editing: Option<Editing>,
}

pub fn ui(
    ui: &mut Ui,
    model: &Model,
    current: Option<SheetId>,
    locks: &HashMap<SheetId, String>,
    state: &mut PagesState,
    l: &Localizer,
) -> Option<PagesEvent> {
    let mut event = None;
    ui.horizontal(|ui| {
        if ui.button(l.text("pages-add")).clicked() {
            event = Some(PagesEvent::New);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::help(ui, l.text("pages-hint"))
        });
    });
    ui.separator();
    egui::ScrollArea::vertical().show(ui, |ui| {
        let sheets = model.sheets_in_order();
        if sheets.is_empty() {
            ui.weak(l.text("pages-empty"));
        }
        for sheet in sheets {
            if let Some(editing) = state.editing.as_mut().filter(|e| e.sheet == sheet.id) {
                let mut done = None;
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut editing.number).range(1..=9999));
                    let title =
                        ui.add(egui::TextEdit::singleline(&mut editing.title).desired_width(120.0));
                    let enter = title.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button(l.text("pages-apply")).clicked() || enter {
                        done = Some(true);
                    }
                    if ui.button(l.text("pages-cancel")).clicked() {
                        done = Some(false);
                    }
                });
                match done {
                    Some(true) => {
                        event = Some(PagesEvent::Execute(Command::UpdateSheet {
                            sheet: sheet.id,
                            number: editing.number,
                            title: editing.title.clone(),
                            function: sheet.function,
                        }));
                        state.editing = None;
                    }
                    Some(false) => state.editing = None,
                    None => {}
                }
                continue;
            }
            let symbols = model.instances_on(sheet.id).count();
            let mut label = l.tr(
                "pages-entry",
                &[
                    ("number", sheet.number.into()),
                    ("title", sheet.title.as_str().into()),
                    ("symbols", symbols.into()),
                ],
            );
            if let Some(user) = locks.get(&sheet.id) {
                label.push_str(&l.tr("pages-locked-by", &[("user", user.as_str().into())]));
            }
            let response = ui.selectable_label(current == Some(sheet.id), label);
            if response.clicked() {
                event = Some(PagesEvent::Open(sheet.id));
            }
            response.context_menu(|ui| {
                if ui.button(l.text("pages-edit")).clicked() {
                    state.editing = Some(Editing {
                        sheet: sheet.id,
                        number: sheet.number,
                        title: sheet.title.clone(),
                    });
                    ui.close();
                }
                if ui.button(l.text("pages-delete")).clicked() {
                    event = Some(PagesEvent::Execute(Command::Delete {
                        target: ObjectRef::new(ObjectKind::Sheet, sheet.id.as_uuid()),
                    }));
                    ui.close();
                }
            });
        }
    });
    event
}
