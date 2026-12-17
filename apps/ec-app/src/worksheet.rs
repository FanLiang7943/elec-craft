//! Worksheet panel: a table of devices, terminals, cables or connections with
//! filtering, multi-selection, cell editing, fill, find and replace and copy.
//! The logic lives in `ec-worksheet`; this module only draws and collects input.

use std::collections::{BTreeSet, HashSet};

use eframe::egui::{self, Align, Key, Layout, Modifiers, Sense, Ui};
use egui_extras::{Column as TableColumn, TableBuilder};

use ec_command::Command;
use ec_i18n::Localizer;
use ec_model::{Model, ObjectRef};
use ec_worksheet::{Field, Filter, SheetKind, Table};

use crate::widgets::{self, EditResult, InlineEdit};

const ROW_HEIGHT: f32 = 22.0;

pub enum WorksheetEvent {
    /// A single row was clicked.
    Select(ObjectRef),
    Execute(Command),
}

pub struct WorksheetPanel {
    kind: SheetKind,
    table: Option<(u64, Table)>,
    filter: Filter,
    /// Visible row indices for a table version and filter.
    visible: Option<(u64, SheetKind, Filter, Vec<usize>)>,
    selected: BTreeSet<ObjectRef>,
    /// Visible position of the last plain or Ctrl click (start of Shift ranges).
    anchor: Option<usize>,
    hidden: HashSet<(SheetKind, Field)>,
    editing: Option<InlineEdit<(ObjectRef, usize)>>,
    edit_column: Option<Field>,
    fill_value: String,
    find: String,
    replace_with: String,
    match_case: bool,
    scroll_to: Option<ObjectRef>,
    pub message: Option<String>,
}

impl Default for WorksheetPanel {
    fn default() -> Self {
        Self {
            kind: SheetKind::Devices,
            table: None,
            filter: Filter::default(),
            visible: None,
            selected: BTreeSet::new(),
            anchor: None,
            hidden: HashSet::new(),
            editing: None,
            edit_column: None,
            fill_value: String::new(),
            find: String::new(),
            replace_with: String::new(),
            match_case: false,
            scroll_to: None,
            message: None,
        }
    }
}

impl WorksheetPanel {
    /// Shows `target` (for example a device selected on the schematic).
    pub fn reveal(&mut self, target: ObjectRef) {
        let kind = match target.kind {
            ec_model::ObjectKind::Device => SheetKind::Devices,
            _ => return,
        };
        if self.kind == kind {
            self.selected = BTreeSet::from([target]);
            self.scroll_to = Some(target);
        }
    }

    fn set_kind(&mut self, kind: SheetKind) {
        if self.kind != kind {
            self.kind = kind;
            self.filter = Filter::default();
            self.selected.clear();
            self.anchor = None;
            self.editing = None;
            self.edit_column = None;
        }
    }

    fn ensure(&mut self, model: &Model, version: u64, l: &Localizer) {
        if self
            .table
            .as_ref()
            .is_none_or(|(v, t)| *v != version || t.kind != self.kind)
        {
            self.table = Some((version, ec_worksheet::build(model, self.kind, l)));
            self.editing = None;
        }
        let (version, table) = self.table.as_ref().expect("table built above");
        let current = self
            .visible
            .as_ref()
            .is_some_and(|(v, k, f, _)| v == version && *k == self.kind && *f == self.filter);
        if !current {
            let rows = table.visible(&self.filter);
            self.visible = Some((*version, self.kind, self.filter.clone(), rows));
        }
    }

    /// Selected rows among the visible ones, in table order.
    fn selected_visible(&self, table: &Table, visible: &[usize]) -> Vec<usize> {
        visible
            .iter()
            .copied()
            .filter(|&r| self.selected.contains(&table.rows[r].target))
            .collect()
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        model: &Model,
        version: u64,
        can_edit: bool,
        l: &Localizer,
    ) -> Option<WorksheetEvent> {
        self.ensure(model, version, l);
        let (_, table) = self.table.take()?;
        let visible = self
            .visible
            .as_ref()
            .map(|(_, _, _, v)| v.clone())
            .unwrap_or_default();
        let mut event = None;
        let shown: Vec<usize> = (0..table.columns.len())
            .filter(|&c| {
                c == 0
                    || !self
                        .hidden
                        .contains(&(self.kind, table.columns[c].field.clone()))
            })
            .collect();
        self.toolbar_ui(ui, &table, &visible, &shown, l);
        if can_edit && let Some(command) = self.batch_ui(ui, model, &table, &visible, l) {
            event = Some(WorksheetEvent::Execute(command));
        }
        ui.separator();
        if let Some(e) = self.table_ui(ui, model, &table, &visible, &shown, can_edit, l) {
            event = Some(e);
        }
        self.table = Some((version, table));
        event
    }

    fn toolbar_ui(
        &mut self,
        ui: &mut Ui,
        table: &Table,
        visible: &[usize],
        shown: &[usize],
        l: &Localizer,
    ) {
        ui.horizontal(|ui| {
            for kind in SheetKind::ALL {
                if ui
                    .selectable_label(self.kind == kind, l.text(kind.title_id()))
                    .clicked()
                {
                    self.set_kind(kind);
                }
            }
            ui.separator();
            ui.add(
                egui::TextEdit::singleline(&mut self.filter.text)
                    .hint_text(l.text("worksheet-filter"))
                    .desired_width(200.0),
            );
            let all = l.text("worksheet-all-columns");
            let current = self
                .filter
                .column
                .and_then(|c| table.columns.get(c))
                .map_or(all.clone(), |c| c.title.clone());
            egui::ComboBox::from_id_salt("ws-filter-column")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.filter.column, None, all);
                    for (i, c) in table.columns.iter().enumerate() {
                        ui.selectable_value(&mut self.filter.column, Some(i), c.title.as_str());
                    }
                });
            let selected = self.selected_visible(table, visible).len();
            ui.label(l.tr(
                "worksheet-count",
                &[
                    ("visible", visible.len().into()),
                    ("total", table.rows.len().into()),
                    ("selected", selected.into()),
                ],
            ));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                widgets::help(ui, l.text("worksheet-hint"));
                if ui.button(l.text("worksheet-copy")).clicked() {
                    let rows = match self.selected_visible(table, visible) {
                        rows if rows.is_empty() => visible.to_vec(),
                        rows => rows,
                    };
                    ui.ctx().copy_text(table.to_tsv(&rows, shown));
                    self.message = Some(l.tr("worksheet-copied", &[("rows", rows.len().into())]));
                }
                ui.menu_button(l.text("worksheet-columns"), |ui| {
                    for c in table.columns.iter().skip(1) {
                        let key = (self.kind, c.field.clone());
                        let mut on = !self.hidden.contains(&key);
                        if ui.checkbox(&mut on, c.title.as_str()).changed() {
                            if on {
                                self.hidden.remove(&key);
                            } else {
                                self.hidden.insert(key);
                            }
                        }
                    }
                });
            });
        });
    }

    /// Fill and find/replace on the selected (or, for replace, visible) rows.
    fn batch_ui(
        &mut self,
        ui: &mut Ui,
        model: &Model,
        table: &Table,
        visible: &[usize],
        l: &Localizer,
    ) -> Option<Command> {
        let editable: Vec<usize> = (0..table.columns.len())
            .filter(|&c| table.columns[c].editable())
            .collect();
        if editable.is_empty() {
            return None;
        }
        if self
            .edit_column
            .as_ref()
            .is_none_or(|f| table.column_of(f).is_none_or(|c| !editable.contains(&c)))
        {
            self.edit_column = Some(table.columns[editable[0]].field.clone());
        }
        let column = self
            .edit_column
            .as_ref()
            .and_then(|f| table.column_of(f))
            .unwrap_or(editable[0]);
        let selected = self.selected_visible(table, visible);
        let mut command = None;
        ui.horizontal(|ui| {
            ui.label(l.text("worksheet-edit-column"));
            egui::ComboBox::from_id_salt("ws-edit-column")
                .selected_text(table.columns[column].title.as_str())
                .show_ui(ui, |ui| {
                    for &c in &editable {
                        let field = table.columns[c].field.clone();
                        ui.selectable_value(
                            &mut self.edit_column,
                            Some(field),
                            table.columns[c].title.as_str(),
                        );
                    }
                });
            ui.separator();
            ui.add(
                egui::TextEdit::singleline(&mut self.fill_value)
                    .hint_text(l.text("worksheet-value"))
                    .desired_width(140.0),
            );
            if ui
                .add_enabled(
                    !selected.is_empty(),
                    egui::Button::new(l.tr("worksheet-fill", &[("count", selected.len().into())])),
                )
                .clicked()
            {
                let targets: Vec<ObjectRef> =
                    selected.iter().map(|&r| table.rows[r].target).collect();
                let field = &table.columns[column].field;
                match ec_worksheet::fill(model, &targets, field, &self.fill_value) {
                    Ok(Some(c)) => command = Some(c),
                    Ok(None) => self.message = Some(l.text("worksheet-nothing")),
                    Err(e) => self.message = Some(l.localize(&e)),
                }
            }
            ui.separator();
            ui.add(
                egui::TextEdit::singleline(&mut self.find)
                    .hint_text(l.text("worksheet-find"))
                    .desired_width(110.0),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.replace_with)
                    .hint_text(l.text("worksheet-replace-with"))
                    .desired_width(110.0),
            );
            ui.checkbox(&mut self.match_case, l.text("worksheet-match-case"));
            let rows = if selected.is_empty() {
                visible
            } else {
                &selected
            };
            if ui
                .add_enabled(
                    !self.find.is_empty(),
                    egui::Button::new(l.tr("worksheet-replace", &[("count", rows.len().into())])),
                )
                .clicked()
            {
                match ec_worksheet::replace(
                    model,
                    table,
                    rows,
                    column,
                    &self.find,
                    &self.replace_with,
                    self.match_case,
                ) {
                    Ok((c, count)) => {
                        self.message = Some(l.tr("worksheet-replaced", &[("count", count.into())]));
                        command = c;
                    }
                    Err(e) => self.message = Some(l.localize(&e)),
                }
            }
        });
        command
    }

    #[allow(clippy::too_many_arguments)]
    fn table_ui(
        &mut self,
        ui: &mut Ui,
        model: &Model,
        table: &Table,
        visible: &[usize],
        shown: &[usize],
        can_edit: bool,
        l: &Localizer,
    ) -> Option<WorksheetEvent> {
        let mut event = None;
        if visible.is_empty() {
            ui.weak(l.text(if table.rows.is_empty() {
                "worksheet-empty"
            } else {
                "worksheet-no-match"
            }));
            return None;
        }
        let select_all = ui.ui_contains_pointer()
            && ui.ctx().memory(|m| m.focused().is_none())
            && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A));
        if select_all {
            self.selected = visible.iter().map(|&r| table.rows[r].target).collect();
        }
        let modifiers = ui.input(|i| i.modifiers);
        let mut builder = TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .min_scrolled_height(0.0);
        for (i, &c) in shown.iter().enumerate() {
            let width = match table.columns[c].field {
                Field::Description | Field::External | Field::Internal => 240.0,
                Field::Pins | Field::Position | Field::Bridge | Field::Cores | Field::CoresUsed => {
                    55.0
                }
                _ => 130.0,
            };
            builder = builder.column(if i + 1 == shown.len() {
                TableColumn::remainder().at_least(60.0)
            } else {
                TableColumn::initial(width).at_least(40.0)
            });
        }
        if let Some(target) = self.scroll_to.take()
            && let Some(position) = visible.iter().position(|&r| table.rows[r].target == target)
        {
            builder = builder.scroll_to_row(position, Some(Align::Center));
        }
        let mut clicked = None;
        let mut start_edit = None;
        let mut editing = self.editing.take();
        builder
            .header(ROW_HEIGHT, |mut header| {
                for &c in shown {
                    header.col(|ui| {
                        let column = &table.columns[c];
                        let title = if column.editable() && can_edit {
                            l.tr(
                                "worksheet-editable-column",
                                &[("title", column.title.as_str().into())],
                            )
                        } else {
                            column.title.clone()
                        };
                        ui.strong(title);
                    });
                }
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, visible.len(), |mut row| {
                    let position = row.index();
                    let data = &table.rows[visible[position]];
                    row.set_selected(self.selected.contains(&data.target));
                    let mut hit = false;
                    for &c in shown {
                        let (_, response) = row.col(|ui| {
                            match editing.as_mut().filter(|e| e.key == (data.target, c)) {
                                Some(edit) => match edit.show(ui) {
                                    EditResult::Pending => {}
                                    EditResult::Cancel => editing = None,
                                    EditResult::Commit(value) => {
                                        editing = None;
                                        let field = &table.columns[c].field;
                                        match ec_worksheet::set(model, data.target, field, &value) {
                                            Ok(Some(command)) => {
                                                event = Some(WorksheetEvent::Execute(command));
                                            }
                                            Ok(None) => {}
                                            Err(e) => self.message = Some(l.localize(&e)),
                                        }
                                    }
                                },
                                None => {
                                    ui.add(
                                        egui::Label::new(data.cells[c].as_str())
                                            .truncate()
                                            .selectable(false),
                                    );
                                }
                            }
                        });
                        if response.double_clicked() && can_edit && table.columns[c].editable() {
                            start_edit =
                                Some(InlineEdit::new((data.target, c), data.cells[c].clone()));
                        }
                        hit |= response.clicked();
                    }
                    if hit || row.response().clicked() {
                        clicked = Some(position);
                    }
                });
            });
        self.editing = start_edit.or(editing);
        if let Some(position) = clicked {
            let target = table.rows[visible[position]].target;
            if modifiers.shift
                && let Some(anchor) = self.anchor.filter(|a| *a < visible.len())
            {
                let (a, b) = (anchor.min(position), anchor.max(position));
                if !modifiers.command {
                    self.selected.clear();
                }
                self.selected
                    .extend(visible[a..=b].iter().map(|&r| table.rows[r].target));
            } else if modifiers.command {
                if !self.selected.remove(&target) {
                    self.selected.insert(target);
                }
                self.anchor = Some(position);
            } else {
                self.selected = BTreeSet::from([target]);
                self.anchor = Some(position);
                event.get_or_insert(WorksheetEvent::Select(target));
            }
        }
        event
    }
}

#[cfg(test)]
mod tests {
    use ec_i18n::Localizer;
    use eframe::egui::{Context, FontId};

    /// Column titles and the hint use a marker the default UI font can draw.
    #[test]
    fn editable_marker_is_drawable() {
        let l = Localizer::new("en-US", &crate::app::resources());
        let title = l.tr("worksheet-editable-column", &[("title", "Tag".into())]);
        assert_eq!(title, "Tag *");
        let ctx = Context::default();
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
        let drawable = ctx.fonts_mut(|f| f.has_glyphs(&FontId::proportional(14.0), &title));
        assert!(drawable);
        assert!(l.text("worksheet-hint").contains("marked *"));
    }
}
