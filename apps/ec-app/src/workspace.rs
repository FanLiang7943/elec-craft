//! An open project: editing session, persistence and the panel contents.

use std::collections::HashMap;

use eframe::egui::{self, Context, Ui};
use eframe::egui_wgpu::RenderState;

use ec_client::RemoteProject;
use ec_command::{Command, Session, UnitOfWork};
use ec_core::Result as CoreResult;
use ec_i18n::Localizer;
use ec_model::{
    DeviceId, Model, NodeId, ObjectKind, ObjectRef, Placement, ProjectId, SheetId, StripId,
};
use ec_report::{Format, ReportKind};
use ec_store::{Store, StoreError};

use crate::app::Tab;
use crate::cables::CablesPanel;
use crate::dialogs::{Dialog, DialogResult, NewKind};
use crate::editor::{self, Action, Editor, EditorInput, Selection};
use crate::issues::{self, IssueRow, IssuesEvent};
use crate::pages::{self, PagesEvent, PagesState};
use crate::reports::ReportsPanel;
use crate::symbols::SymbolEditor;
use crate::terminals::TerminalsPanel;
use crate::tree;
use crate::worksheet::{WorksheetEvent, WorksheetPanel};

/// Where the project lives: a local store edited by a local session, or a
/// replica of a project on the multi-user server.
enum Backend {
    Local {
        store: Box<dyn Store>,
        project: ProjectId,
        session: Session,
    },
    Remote(RemoteProject),
}

impl Backend {
    fn model(&self) -> &Model {
        match self {
            Backend::Local { session, .. } => session.model(),
            Backend::Remote(remote) => remote.model(),
        }
    }
}

pub struct Workspace {
    backend: Backend,
    /// The sheet locked on the server while it is open (multi-user mode).
    locked_sheet: Option<SheetId>,
    /// The sheet for which locking was last attempted.
    lock_attempt: Option<SheetId>,
    /// Incremented on every model change; caches compare against it.
    version: u64,
    sheet: Option<SheetId>,
    pub editor: Editor,
    worksheet: WorksheetPanel,
    device_counts: HashMap<NodeId, usize>,
    cached_version: Option<u64>,
    selection: Option<Selection>,
    pub message: Option<String>,
    pages: PagesState,
    symbols: SymbolEditor,
    issues: Option<(u64, Vec<IssueRow>)>,
    terminals: TerminalsPanel,
    cables: CablesPanel,
    reports: ReportsPanel,
    dialog: Option<Dialog>,
    /// A panel that should be brought to the front.
    pub focus_tab: Option<Tab>,
}

impl Workspace {
    pub fn open(
        store: Box<dyn Store>,
        project: ProjectId,
        render_state: Option<RenderState>,
    ) -> Result<Self, (Box<dyn Store>, StoreError)> {
        let (model, history) = match store.load(project) {
            Ok(loaded) => loaded,
            Err(e) => return Err((store, e)),
        };
        Ok(Self::new(
            Backend::Local {
                store,
                project,
                session: Session::new(model, history),
            },
            render_state,
        ))
    }

    /// Opens a project of the multi-user server.
    pub fn open_remote(project: RemoteProject, render_state: Option<RenderState>) -> Self {
        Self::new(Backend::Remote(project), render_state)
    }

    fn new(backend: Backend, render_state: Option<RenderState>) -> Self {
        let sheet = backend.model().sheets_in_order().first().map(|s| s.id);
        Self {
            backend,
            locked_sheet: None,
            lock_attempt: None,
            version: 0,
            sheet,
            editor: Editor::new(render_state),
            worksheet: WorksheetPanel::default(),
            device_counts: HashMap::new(),
            cached_version: None,
            selection: None,
            message: None,
            pages: PagesState::default(),
            symbols: SymbolEditor::new(),
            issues: None,
            terminals: TerminalsPanel::default(),
            cables: CablesPanel::default(),
            reports: ReportsPanel::default(),
            dialog: None,
            focus_tab: None,
        }
    }

    /// `CODE – Name` of the project.
    pub fn title(&self) -> String {
        let project = &self.backend.model().project;
        format!("{} – {}", project.code, project.name)
    }

    /// Whether the user may change the project (viewers on the server may not).
    pub fn can_edit(&self) -> bool {
        self.remote().is_none_or(|r| r.connection().role.can_edit())
    }

    /// Opens a "new object" dialog. New strips and cables default to the
    /// function of the open sheet.
    pub fn open_dialog(&mut self, kind: NewKind) {
        if !self.can_edit() {
            return;
        }
        let model = self.backend.model();
        let placement = Placement {
            function: self
                .sheet
                .and_then(|s| model.sheets.get(&s))
                .and_then(|s| s.function),
            ..Placement::default()
        };
        self.dialog = Some(Dialog::new(kind, model, placement));
    }

    /// Shows the open dialog; a created object is selected in its panel.
    pub fn dialog_ui(&mut self, ctx: &Context, l: &Localizer) {
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        let command = match dialog.ui(ctx, self.backend.model(), l) {
            DialogResult::Pending => return,
            DialogResult::Cancel => {
                self.dialog = None;
                return;
            }
            DialogResult::Create(command) => command,
        };
        self.dialog = None;
        let created = command.clone();
        self.execute(l, command);
        let model = self.backend.model();
        match created {
            Command::CreateSheet { id, .. } if model.sheets.contains_key(&id) => {
                self.sheet = Some(id);
                self.focus_tab = Some(Tab::Schematic);
            }
            Command::CreateStrip { id, .. } if model.strips.contains_key(&id) => {
                self.terminals.select(id);
                self.focus_tab = Some(Tab::Terminals);
            }
            Command::CreateCable { id, .. } if model.cables.contains_key(&id) => {
                self.cables.select(id);
                self.focus_tab = Some(Tab::Cables);
            }
            Command::CreateCableType { .. } => self.focus_tab = Some(Tab::Cables),
            _ => {}
        }
    }

    /// The object Edit > Delete removes: the selected symbol, wire or device.
    pub fn delete_target(&self) -> Option<ObjectRef> {
        match self.selection? {
            Selection::Device(d) => Some(ObjectRef::new(ObjectKind::Device, d.as_uuid())),
            other => editor::delete_target(self.backend.model(), Some(other), false),
        }
    }

    pub fn delete_selection(&mut self, l: &Localizer) {
        if let Some(target) = self.delete_target() {
            self.execute(l, Command::Delete { target });
            self.selection = None;
        }
    }

    /// The terminal strip chosen in the Terminals panel.
    pub fn current_strip(&self) -> Option<StripId> {
        self.terminals
            .strip()
            .filter(|s| self.backend.model().strips.contains_key(s))
    }

    pub fn allocate_terminals(&mut self, l: &Localizer) {
        if let Some(strip) = self.current_strip() {
            let connections = ec_rules::allocation::candidates(self.backend.model(), strip);
            self.execute(l, Command::AllocateTerminals { strip, connections });
            self.focus_tab = Some(Tab::Terminals);
        }
    }

    pub fn renumber_terminals(&mut self, l: &Localizer) {
        if let Some(strip) = self.current_strip() {
            self.execute(l, Command::RenumberTerminals { strip, start: 1 });
            self.focus_tab = Some(Tab::Terminals);
        }
    }

    /// Writes all sheets, or the open sheet, as PDF to the report folder.
    pub fn export_sheets_pdf(&mut self, current: bool, l: &Localizer) {
        let model = self.backend.model();
        let (sheets, name): (Vec<SheetId>, String) = if current {
            let sheet = self.sheet.and_then(|s| model.sheets.get(&s));
            (
                sheet.map(|s| s.id).into_iter().collect(),
                format!(
                    "{}-sheet-{}.pdf",
                    model.project.code,
                    sheet.map_or(0, |s| s.number)
                ),
            )
        } else {
            (
                model.sheets_in_order().iter().map(|s| s.id).collect(),
                format!("{}-sheets.pdf", model.project.code),
            )
        };
        let file = std::path::PathBuf::from(self.reports.folder().trim()).join(name);
        let result = ec_report::font::pdf_font_path()
            .and_then(|path| std::fs::read(path).ok())
            .ok_or(ec_report::ReportError::InvalidFont)
            .and_then(|data| ec_report::PdfFont::new(data, 0))
            .and_then(|font| ec_report::sheets_to_pdf(model, &sheets, &font))
            .map_err(|e| l.localize(&e))
            .and_then(|bytes| {
                std::fs::write(&file, bytes).map_err(|e| {
                    l.tr(
                        "reports-write-failed",
                        &[
                            ("file", file.display().to_string().into()),
                            ("detail", e.to_string().into()),
                        ],
                    )
                })
            });
        self.message = Some(match result {
            Ok(()) => l.tr(
                "pdf-written",
                &[
                    ("pages", sheets.len().into()),
                    ("file", file.display().to_string().into()),
                ],
            ),
            Err(message) => message,
        });
    }

    /// Writes a Visio drawing to the report folder, named after the content.
    pub fn export_visio(&mut self, content: ec_io_visio::VisioContent, l: &Localizer) {
        let suffix = match (content.sheets, content.terminals, content.cables) {
            (true, false, false) => "sheets",
            (false, true, false) => "terminals",
            (false, false, true) => "cables",
            _ => "drawing",
        };
        let model = self.backend.model();
        let file = std::path::PathBuf::from(self.reports.folder().trim())
            .join(format!("{}-{suffix}.vsdx", model.project.code));
        let drawing = ec_io_visio::build(model, content, l);
        let result = ec_io_visio::to_vsdx(&drawing)
            .map_err(|e| l.localize(&e))
            .and_then(|bytes| {
                std::fs::write(&file, bytes).map_err(|e| {
                    l.tr(
                        "reports-write-failed",
                        &[
                            ("file", file.display().to_string().into()),
                            ("detail", e.to_string().into()),
                        ],
                    )
                })
            });
        self.message = Some(match result {
            Ok(()) => l.tr(
                "visio-written",
                &[
                    ("pages", drawing.pages.len().into()),
                    ("file", file.display().to_string().into()),
                ],
            ),
            Err(message) => message,
        });
    }

    pub fn export_report(&mut self, kind: ReportKind, format: Format, l: &Localizer) {
        let message = self
            .reports
            .export_kind(self.backend.model(), self.version, kind, format, l);
        self.message = Some(message);
    }

    /// Triangles of the open sheet (for the About dialog).
    pub fn triangle_count(&self) -> usize {
        self.editor.triangle_count()
    }

    /// The server connection, in multi-user mode.
    pub fn remote(&self) -> Option<&RemoteProject> {
        match &self.backend {
            Backend::Remote(remote) => Some(remote),
            Backend::Local { .. } => None,
        }
    }

    /// Applies changes pushed by the server and keeps the open sheet locked.
    /// Returns whether the model or the locks changed.
    pub fn poll(&mut self, l: &Localizer) -> bool {
        let Backend::Remote(remote) = &mut self.backend else {
            return false;
        };
        let changed = match remote.poll() {
            Ok(changed) => changed,
            Err(e) => {
                self.message = Some(l.localize(&e));
                // Try to recover by reloading the project state.
                remote.resync().is_ok()
            }
        };
        if changed {
            self.version += 1;
        }
        self.sync_sheet_lock(l);
        changed
    }

    /// Locks the open sheet on the server and releases the previous one.
    fn sync_sheet_lock(&mut self, l: &Localizer) {
        let Backend::Remote(remote) = &mut self.backend else {
            return;
        };
        if self.lock_attempt == self.sheet {
            return;
        }
        self.lock_attempt = self.sheet;
        if let Some(old) = self.locked_sheet.take() {
            let _ = remote.unlock(ObjectRef::new(ObjectKind::Sheet, old.as_uuid()));
        }
        if !remote.connection().role.can_edit() {
            return;
        }
        if let Some(sheet) = self.sheet {
            match remote.lock(ObjectRef::new(ObjectKind::Sheet, sheet.as_uuid())) {
                Ok(()) => self.locked_sheet = Some(sheet),
                Err(e) => self.message = Some(l.localize(&e)),
            }
        }
    }

    /// Users holding sheet locks (multi-user mode).
    fn sheet_locks(&self) -> HashMap<SheetId, String> {
        self.remote()
            .map(|r| {
                r.locks()
                    .iter()
                    .filter(|lock| lock.target.kind == ObjectKind::Sheet)
                    .map(|lock| (SheetId(lock.target.id), lock.user.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// In multi-user mode the server decides whether there is something to undo.
    pub fn can_undo(&self) -> bool {
        match &self.backend {
            Backend::Local { session, .. } => !session.history().done.is_empty(),
            Backend::Remote(remote) => remote.connection().role.can_edit(),
        }
    }

    pub fn can_redo(&self) -> bool {
        match &self.backend {
            Backend::Local { session, .. } => !session.history().undone.is_empty(),
            Backend::Remote(remote) => remote.connection().role.can_edit(),
        }
    }

    fn refresh(&mut self) {
        if self.cached_version == Some(self.version) {
            return;
        }
        let model = self.backend.model();
        self.device_counts.clear();
        for d in model.devices.values() {
            for (_, node) in d.placement.nodes() {
                for ancestor in model.node_ancestors(node) {
                    *self.device_counts.entry(ancestor).or_default() += 1;
                }
            }
        }
        if self.sheet.is_none_or(|s| !model.sheets.contains_key(&s)) {
            self.sheet = model.sheets_in_order().first().map(|s| s.id);
        }
        let stale = match self.selection {
            Some(Selection::Device(d)) => !model.devices.contains_key(&d),
            Some(Selection::Instance(i)) => !model.symbol_instances.contains_key(&i),
            Some(Selection::Wire(w)) => !model.wires.contains_key(&w),
            None => false,
        };
        if stale {
            self.selection = None;
        }
        self.cached_version = Some(self.version);
    }

    /// Persists a unit of work; on failure the model is reloaded from the store.
    fn persist(
        &mut self,
        l: &Localizer,
        result: CoreResult<UnitOfWork>,
        done_id: &str,
        label: &str,
    ) {
        let Backend::Local { store, project, .. } = &mut self.backend else {
            return;
        };
        match result {
            Ok(work) => match store.commit(*project, &work) {
                Ok(()) => {
                    self.version += 1;
                    self.message = Some(l.tr(done_id, &[("command", l.text(label).into())]));
                }
                Err(e) => {
                    self.message = Some(l.localize(&e));
                    self.reload(l);
                }
            },
            Err(e) => self.message = Some(l.localize(&e)),
        }
    }

    fn reload(&mut self, l: &Localizer) {
        let Backend::Local {
            store,
            project,
            session,
        } = &mut self.backend
        else {
            return;
        };
        match store.load(*project) {
            Ok((model, history)) => {
                *session = Session::new(model, history);
                self.version += 1;
            }
            Err(e) => self.message = Some(l.localize(&e)),
        }
    }

    /// Reports the outcome of a server operation; the replica already
    /// contains the changes (or is up to date after a rejection).
    fn remote_done(
        &mut self,
        l: &Localizer,
        result: ec_client::Result<()>,
        done_id: &str,
        label: &str,
    ) {
        self.version += 1;
        self.message = Some(match result {
            Ok(()) => l.tr(done_id, &[("command", l.text(label).into())]),
            Err(e) => l.localize(&e),
        });
    }

    pub fn execute(&mut self, l: &Localizer, command: Command) {
        let label = command.label_id();
        match &mut self.backend {
            Backend::Local { session, .. } => {
                let result = session.execute(command);
                self.persist(l, result, "msg-done", label);
            }
            Backend::Remote(remote) => {
                let result = remote.execute(command);
                self.remote_done(l, result, "msg-done", label);
            }
        }
    }

    pub fn undo(&mut self, l: &Localizer) {
        match &mut self.backend {
            Backend::Local { session, .. } => {
                let label = session
                    .history()
                    .done
                    .last()
                    .map_or("command-batch", |e| e.command.label_id());
                let result = session.undo();
                self.persist(l, result, "msg-undone", label);
            }
            Backend::Remote(remote) => {
                let result = remote.undo();
                self.remote_done(l, result, "msg-done", "command-undo");
            }
        }
    }

    pub fn redo(&mut self, l: &Localizer) {
        match &mut self.backend {
            Backend::Local { session, .. } => {
                let label = session
                    .history()
                    .undone
                    .last()
                    .map_or("command-batch", |e| e.command.label_id());
                let result = session.redo();
                self.persist(l, result, "msg-redone", label);
            }
            Backend::Remote(remote) => {
                let result = remote.redo();
                self.remote_done(l, result, "msg-done", "command-redo");
            }
        }
    }

    fn select(&mut self, selection: Option<Selection>) {
        self.selection = selection;
        if let Some(device) = selection.and_then(|s| s.device(self.backend.model())) {
            self.worksheet
                .reveal(ObjectRef::new(ObjectKind::Device, device.as_uuid()));
        }
    }

    pub fn pages_ui(&mut self, ui: &mut Ui, l: &Localizer) {
        self.refresh();
        let locks = self.sheet_locks();
        let event = pages::ui(
            ui,
            self.backend.model(),
            self.sheet,
            &locks,
            &mut self.pages,
            l,
        );
        match event {
            Some(PagesEvent::Open(sheet)) => self.sheet = Some(sheet),
            Some(PagesEvent::New) => self.open_dialog(NewKind::Sheet),
            Some(PagesEvent::Execute(command)) => self.execute(l, command),
            None => {}
        }
    }

    /// Selects a symbol instance and shows it on its sheet.
    fn focus(&mut self, instance: ec_model::SymbolInstanceId) {
        let model = self.backend.model();
        if let Some(i) = model.symbol_instances.get(&instance) {
            self.sheet = Some(i.sheet);
            self.editor.show(model, instance);
            self.select(Some(Selection::Instance(instance)));
        }
    }

    pub fn symbols_ui(&mut self, ui: &mut Ui, l: &Localizer) {
        if let Some(command) = self.symbols.ui(ui, self.backend.model(), self.version, l) {
            self.execute(l, command);
        }
    }

    pub fn issues_ui(&mut self, ui: &mut Ui, l: &Localizer) {
        self.refresh();
        if self.issues.as_ref().is_none_or(|(v, _)| *v != self.version) {
            self.issues = Some((self.version, issues::collect(self.backend.model(), l)));
        }
        let rows = self.issues.as_ref().map_or(&[][..], |(_, r)| r.as_slice());
        match issues::ui(ui, self.backend.model(), rows, l) {
            Some(IssuesEvent::Focus(instance)) => self.focus(instance),
            Some(IssuesEvent::Execute(command)) => self.execute(l, command),
            None => {}
        }
    }

    pub fn terminals_ui(&mut self, ui: &mut Ui, l: &Localizer) {
        if let Some(command) = self.terminals.ui(ui, self.backend.model(), self.version, l) {
            self.execute(l, command);
        }
        if let Some(kind) = self.terminals.request.take() {
            self.open_dialog(kind);
        }
    }

    pub fn cables_ui(&mut self, ui: &mut Ui, l: &Localizer) {
        if let Some(command) = self.cables.ui(ui, self.backend.model(), self.version, l) {
            self.execute(l, command);
        }
        if let Some(message) = self.cables.message.take() {
            self.message = Some(message);
        }
        if let Some(kind) = self.cables.request.take() {
            self.open_dialog(kind);
        }
    }

    pub fn reports_ui(&mut self, ui: &mut Ui, l: &Localizer) {
        if let Some(message) = self.reports.ui(ui, self.backend.model(), self.version, l) {
            self.message = Some(message);
        }
    }

    pub fn structure_ui(&mut self, ui: &mut Ui, l: &Localizer) {
        self.refresh();
        tree::ui(ui, self.backend.model(), &self.device_counts, l);
    }

    pub fn schematic_ui(&mut self, ui: &mut Ui, l: &Localizer) {
        self.refresh();
        let Some(sheet) = self.sheet else {
            ui.centered_and_justified(|ui| ui.weak(l.text("schematic-no-sheet")));
            return;
        };
        let actions = self.editor.ui(
            ui,
            &EditorInput {
                model: self.backend.model(),
                sheet,
                version: self.version,
                selection: self.selection,
                l,
            },
        );
        for action in actions {
            match action {
                Action::Execute(command) => {
                    self.execute(l, command);
                    self.refresh();
                }
                Action::Select(selection) => self.select(selection),
            }
        }
    }

    pub fn worksheet_ui(&mut self, ui: &mut Ui, l: &Localizer) {
        self.refresh();
        let can_edit = self.can_edit();
        let model = self.backend.model();
        match self.worksheet.ui(ui, model, self.version, can_edit, l) {
            Some(WorksheetEvent::Select(target)) if target.kind == ObjectKind::Device => {
                let device = DeviceId(target.id);
                self.selection = Some(Selection::Device(device));
                if let Some(main) = model.main_instance(device) {
                    let (sheet, instance) = (main.sheet, main.id);
                    self.sheet = Some(sheet);
                    self.editor.show(model, instance);
                }
            }
            Some(WorksheetEvent::Select(_)) => {}
            Some(WorksheetEvent::Execute(command)) => self.execute(l, command),
            None => {}
        }
        if let Some(message) = self.worksheet.message.take() {
            self.message = Some(message);
        }
    }

    pub fn status_ui(&self, ui: &mut Ui, l: &Localizer) {
        ui.label(self.title());
        ui.separator();
        if let Some(remote) = self.remote() {
            let conn = remote.connection();
            ui.label(l.tr(
                "status-remote",
                &[
                    ("user", conn.user.as_str().into()),
                    ("role", l.text(&format!("role-{}", conn.role.key())).into()),
                ],
            ));
            ui.separator();
        }
        let model = self.backend.model();
        if let Some(sheet) = self.sheet.and_then(|s| model.sheets.get(&s)) {
            ui.label(l.tr(
                "status-sheet",
                &[
                    ("sheet", sheet.number.into()),
                    ("title", sheet.title.as_str().into()),
                    ("symbols", model.instances_on(sheet.id).count().into()),
                ],
            ));
            ui.separator();
        }
        if let Some(device) = self
            .selection
            .and_then(|s| s.device(model))
            .and_then(|d| model.devices.get(&d))
        {
            ui.label(l.tr(
                "status-selected",
                &[(
                    "designation",
                    ec_rules::designation::device(model, device).into(),
                )],
            ));
            ui.separator();
        }
        if let Some(message) = &self.message {
            ui.label(egui::RichText::new(message).strong());
        }
    }
}
