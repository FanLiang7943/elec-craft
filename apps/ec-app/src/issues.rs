//! Issues panel: results of the project and schematic checks.

use eframe::egui::{self, Ui};

use ec_command::{Command, PinRef};
use ec_i18n::Localizer;
use ec_model::{Model, SymbolInstanceId, WireId};

/// One issue as shown in the panel.
pub struct IssueRow {
    pub text: String,
    pub focus: Option<SymbolInstanceId>,
}

pub fn collect(model: &Model, l: &Localizer) -> Vec<IssueRow> {
    let mut rows: Vec<IssueRow> = ec_rules::check::run(model)
        .iter()
        .map(|i| IssueRow {
            text: l.localize(i),
            focus: None,
        })
        .collect();
    rows.extend(ec_schematic::check::run(model).iter().map(|i| IssueRow {
        text: l.localize(i),
        focus: i.focus(),
    }));
    rows
}

/// Commands drawing all undrawn connections whose pins are drawn.
pub fn draw_missing(model: &Model) -> Vec<Command> {
    ec_schematic::undrawn_connections(model)
        .into_iter()
        .map(|u| Command::DrawWire {
            id: WireId::generate(),
            second_id: WireId::generate(),
            connection: u.connection,
            from: PinRef {
                instance: u.from.0,
                index: u.from.1,
            },
            to: PinRef {
                instance: u.to.0,
                index: u.to.1,
            },
        })
        .collect()
}

pub enum IssuesEvent {
    Focus(SymbolInstanceId),
    Execute(Command),
}

pub fn ui(ui: &mut Ui, model: &Model, rows: &[IssueRow], l: &Localizer) -> Option<IssuesEvent> {
    let mut event = None;
    let missing = ec_schematic::undrawn_connections(model).len();
    ui.horizontal(|ui| {
        ui.label(if rows.is_empty() {
            l.text("issues-none")
        } else {
            l.tr("issues-count", &[("count", rows.len().into())])
        });
        if ui
            .add_enabled(
                missing > 0,
                egui::Button::new(l.tr("issues-draw-missing", &[("count", missing.into())])),
            )
            .clicked()
        {
            event = Some(IssuesEvent::Execute(Command::Batch {
                commands: draw_missing(model),
            }));
        }
    });
    ui.separator();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for row in rows {
            let response = ui.add_enabled(
                row.focus.is_some(),
                egui::Button::new(&row.text).frame(false).wrap(),
            );
            if response.clicked()
                && let Some(instance) = row.focus
            {
                event = Some(IssuesEvent::Focus(instance));
            }
        }
    });
    event
}
