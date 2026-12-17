//! Start page: choose the data source (local database or multi-user server)
//! and open or create a project.

use eframe::egui::{self, Align, Context, Key, Layout, Sense, Ui};
use eframe::egui_wgpu::RenderState;
use egui_extras::{Column, TableBuilder};

use ec_client::Connection;
use ec_i18n::Localizer;
use ec_model::{Project, ProjectId};
use ec_store::{Store, StoreError};

use crate::settings::{Mode, Settings};
use crate::store::{self, OpenError};
use crate::workspace::Workspace;

const ROW_HEIGHT: f32 = 24.0;
const ERROR: egui::Color32 = egui::Color32::from_rgb(190, 30, 30);

struct ProjectRow {
    id: ProjectId,
    code: String,
    name: String,
}

#[derive(Default)]
struct NewProject {
    code: String,
    name: String,
    error: Option<String>,
}

pub struct Home {
    settings: Settings,
    store: Option<Box<dyn Store>>,
    password: String,
    conn: Option<Connection>,
    projects: Vec<ProjectRow>,
    search: String,
    selected: Option<ProjectId>,
    new_project: Option<NewProject>,
    message: Option<String>,
    /// Project code to open as soon as the project list is available.
    wanted: Option<String>,
}

impl Home {
    /// Opens the local database right away; the server needs a login first.
    pub fn new(settings: Settings, wanted: Option<String>, l: &Localizer) -> Self {
        let mut home = Self {
            settings,
            store: None,
            password: String::new(),
            conn: None,
            projects: Vec::new(),
            search: String::new(),
            selected: None,
            new_project: None,
            message: None,
            wanted,
        };
        if home.settings.mode == Mode::Local {
            home.connect_local(l);
        }
        home
    }

    /// The start page of a server session that is already logged in.
    pub fn with_connection(settings: Settings, conn: Connection, l: &Localizer) -> Self {
        let mut home = Self::new(
            Settings {
                mode: Mode::Server,
                ..settings
            },
            None,
            l,
        );
        home.conn = Some(conn);
        home.reload_projects(l);
        home
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn show_new_project(&mut self) {
        if self.can_create() {
            self.new_project = Some(NewProject::default());
        }
    }

    /// Text for the status bar: the current data source.
    pub fn status(&self, l: &Localizer) -> String {
        match (self.settings.mode, &self.conn) {
            (Mode::Local, _) => l.tr(
                "home-status-local",
                &[("db", self.settings.db.as_str().into())],
            ),
            (Mode::Server, Some(conn)) => l.tr(
                "home-status-server",
                &[
                    ("url", self.settings.server.as_str().into()),
                    ("user", conn.user.as_str().into()),
                    ("role", l.text(&format!("role-{}", conn.role.key())).into()),
                ],
            ),
            (Mode::Server, None) => l.tr(
                "home-status-offline",
                &[("url", self.settings.server.as_str().into())],
            ),
        }
    }

    fn can_create(&self) -> bool {
        match self.settings.mode {
            Mode::Local => self.store.is_some(),
            Mode::Server => self.conn.as_ref().is_some_and(|c| c.role.can_admin()),
        }
    }

    fn connected(&self) -> bool {
        match self.settings.mode {
            Mode::Local => self.store.is_some(),
            Mode::Server => self.conn.is_some(),
        }
    }

    fn connect_local(&mut self, l: &Localizer) {
        self.store = None;
        self.projects.clear();
        self.selected = None;
        match store::open(self.settings.db.trim()) {
            Ok(store) => {
                self.store = Some(store);
                self.message = None;
                self.settings.save();
                self.reload_projects(l);
            }
            Err(OpenError::NoMySqlUrl) => self.message = Some(l.text("home-no-mysql-url")),
            Err(OpenError::Store(e)) => self.message = Some(l.localize(&e)),
        }
    }

    fn login(&mut self, l: &Localizer) {
        let password = std::mem::take(&mut self.password);
        match Connection::login(
            self.settings.server.trim(),
            self.settings.user.trim(),
            &password,
        ) {
            Ok(conn) => {
                self.conn = Some(conn);
                self.message = None;
                self.settings.save();
                self.reload_projects(l);
            }
            Err(e) => self.message = Some(l.localize(&e)),
        }
    }

    fn logout(&mut self) {
        if let Some(conn) = self.conn.take() {
            let _ = conn.logout();
        }
        self.projects.clear();
        self.selected = None;
    }

    fn reload_projects(&mut self, l: &Localizer) {
        let rows: Result<Vec<ProjectRow>, String> =
            match (self.settings.mode, &self.store, &self.conn) {
                (Mode::Local, Some(store), _) => store
                    .projects()
                    .map(|ps| {
                        ps.into_iter()
                            .map(|p| ProjectRow {
                                id: p.id,
                                code: p.code,
                                name: p.name,
                            })
                            .collect()
                    })
                    .map_err(|e| l.localize(&e)),
                (Mode::Server, _, Some(conn)) => conn
                    .projects()
                    .map(|ps| {
                        ps.into_iter()
                            .map(|p| ProjectRow {
                                id: p.id,
                                code: p.code,
                                name: p.name,
                            })
                            .collect()
                    })
                    .map_err(|e| l.localize(&e)),
                _ => Ok(Vec::new()),
            };
        match rows {
            Ok(mut rows) => {
                rows.sort_by(|a, b| ec_rules::designation::natural_cmp(&a.code, &b.code));
                self.projects = rows;
            }
            Err(message) => self.message = Some(message),
        }
        if self
            .selected
            .is_none_or(|s| !self.projects.iter().any(|p| p.id == s))
        {
            self.selected = self.projects.first().map(|p| p.id);
        }
    }

    /// The project requested on the command line, once it is listed.
    fn wanted_project(&mut self, l: &Localizer) -> Option<ProjectId> {
        if !self.connected() {
            return None;
        }
        let code = self.wanted.take()?;
        let found = self.projects.iter().find(|p| p.code == code).map(|p| p.id);
        if found.is_none() {
            self.message = Some(l.localize(&StoreError::ProjectNotFound(code)));
        }
        found
    }

    fn create(&mut self, l: &Localizer) -> Option<ProjectId> {
        let dialog = self.new_project.as_mut()?;
        let code = dialog.code.trim().to_owned();
        let name = dialog.name.trim().to_owned();
        if code.is_empty() {
            dialog.error = Some(l.localize(&ec_core::Error::InvalidValue {
                field: "code",
                value: String::new(),
            }));
            return None;
        }
        let result = match (&mut self.store, &self.conn) {
            (Some(store), _) if self.settings.mode == Mode::Local => {
                let project = Project {
                    id: ProjectId::generate(),
                    rev: 1,
                    code,
                    name,
                };
                store
                    .create_project(&project)
                    .map(|()| project.id)
                    .map_err(|e| l.localize(&e))
            }
            (_, Some(conn)) => conn
                .create_project(&code, &name)
                .map(|p| p.id)
                .map_err(|e| l.localize(&e)),
            _ => return None,
        };
        match result {
            Ok(id) => {
                self.new_project = None;
                Some(id)
            }
            Err(message) => {
                if let Some(dialog) = self.new_project.as_mut() {
                    dialog.error = Some(message);
                }
                None
            }
        }
    }

    /// Opens a project; on failure the start page shows the error.
    pub fn open(
        &mut self,
        id: ProjectId,
        render_state: Option<RenderState>,
        l: &Localizer,
    ) -> Option<Workspace> {
        match self.settings.mode {
            Mode::Local => {
                let store = self.store.take()?;
                match Workspace::open(store, id, render_state) {
                    Ok(ws) => Some(ws),
                    Err((store, e)) => {
                        self.store = Some(store);
                        self.message = Some(l.localize(&e));
                        None
                    }
                }
            }
            Mode::Server => {
                let conn = self.conn.as_ref()?;
                match conn.open(id) {
                    Ok(project) => Some(Workspace::open_remote(project, render_state)),
                    Err(e) => {
                        self.message = Some(l.localize(&e));
                        None
                    }
                }
            }
        }
    }

    /// Draws the start page; returns the project to open.
    pub fn ui(&mut self, ui: &mut Ui, l: &Localizer) -> Option<ProjectId> {
        let mut open = self.wanted_project(l);
        egui::Panel::left("home-source")
            .resizable(false)
            .exact_size(320.0)
            .show(ui, |ui| {
                if let Some(id) = self.source_ui(ui, l) {
                    open = Some(id);
                }
            });
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(id) = self.projects_ui(ui, l) {
                open = Some(id);
            }
        });
        if let Some(id) = self.new_project_ui(ui.ctx(), l) {
            open = Some(id);
        }
        open
    }

    fn source_ui(&mut self, ui: &mut Ui, l: &Localizer) -> Option<ProjectId> {
        ui.add_space(8.0);
        ui.heading(l.text("app-title"));
        ui.weak(l.text("app-subtitle"));
        ui.add_space(16.0);
        ui.strong(l.text("home-source"));
        ui.add_space(4.0);
        let before = self.settings.mode;
        ui.radio_value(&mut self.settings.mode, Mode::Local, l.text("home-local"));
        ui.radio_value(&mut self.settings.mode, Mode::Server, l.text("home-server"));
        if self.settings.mode != before {
            self.message = None;
            self.projects.clear();
            self.selected = None;
            match self.settings.mode {
                Mode::Local => {
                    self.logout();
                    self.connect_local(l);
                }
                Mode::Server => {
                    self.store = None;
                    self.settings.save();
                }
            }
        }
        ui.add_space(12.0);
        let width = ui.available_width();
        match self.settings.mode {
            Mode::Local => {
                ui.label(l.text("home-database"));
                let field =
                    ui.add(egui::TextEdit::singleline(&mut self.settings.db).desired_width(width));
                ui.weak(l.text("home-database-hint"));
                ui.add_space(4.0);
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if ui.button(l.text("home-open-database")).clicked() || enter {
                    self.connect_local(l);
                }
            }
            Mode::Server => match &self.conn {
                None => {
                    ui.label(l.text("login-url"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.settings.server).desired_width(width),
                    );
                    ui.label(l.text("login-user"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.settings.user).desired_width(width),
                    );
                    ui.label(l.text("login-password"));
                    let password = ui.add(
                        egui::TextEdit::singleline(&mut self.password)
                            .password(true)
                            .desired_width(width),
                    );
                    ui.add_space(4.0);
                    let enter = password.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if ui.button(l.text("login-button")).clicked() || enter {
                        self.login(l);
                    }
                }
                Some(conn) => {
                    ui.label(l.tr(
                        "home-logged-in",
                        &[
                            ("url", self.settings.server.as_str().into()),
                            ("user", conn.user.as_str().into()),
                            ("role", l.text(&format!("role-{}", conn.role.key())).into()),
                        ],
                    ));
                    ui.add_space(4.0);
                    if ui.button(l.text("login-logout")).clicked() {
                        self.logout();
                    }
                }
            },
        }
        if let Some(message) = &self.message {
            ui.add_space(12.0);
            ui.colored_label(ERROR, message);
        }
        None
    }

    fn projects_ui(&mut self, ui: &mut Ui, l: &Localizer) -> Option<ProjectId> {
        let mut open = None;
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.heading(l.text("home-projects"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text(l.text("home-search"))
                        .desired_width(220.0),
                );
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.can_create(),
                    egui::Button::new(l.text("home-new-project")),
                )
                .clicked()
            {
                self.show_new_project();
            }
            if ui
                .add_enabled(
                    self.selected.is_some(),
                    egui::Button::new(l.text("home-open-project")),
                )
                .clicked()
            {
                open = self.selected;
            }
            if ui
                .add_enabled(self.connected(), egui::Button::new(l.text("home-refresh")))
                .clicked()
            {
                self.reload_projects(l);
            }
        });
        ui.add_space(8.0);
        if !self.connected() {
            ui.weak(l.text(match self.settings.mode {
                Mode::Local => "home-not-connected-local",
                Mode::Server => "home-not-connected-server",
            }));
            return open;
        }
        if self.projects.is_empty() {
            ui.weak(l.text("home-no-projects"));
            return open;
        }
        let needle = self.search.trim().to_lowercase();
        let visible: Vec<&ProjectRow> = self
            .projects
            .iter()
            .filter(|p| {
                needle.is_empty()
                    || p.code.to_lowercase().contains(&needle)
                    || p.name.to_lowercase().contains(&needle)
            })
            .collect();
        let mut clicked = None;
        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::initial(160.0).at_least(80.0))
            .column(Column::remainder().at_least(160.0))
            .min_scrolled_height(0.0)
            .header(ROW_HEIGHT, |mut header| {
                for id in ["home-col-code", "home-col-name"] {
                    header.col(|ui| {
                        ui.strong(l.text(id));
                    });
                }
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, visible.len(), |mut row| {
                    let p = visible[row.index()];
                    row.set_selected(self.selected == Some(p.id));
                    row.col(|ui| {
                        ui.label(&p.code);
                    });
                    row.col(|ui| {
                        ui.label(&p.name);
                    });
                    let response = row.response();
                    if response.double_clicked() {
                        open = Some(p.id);
                    } else if response.clicked() {
                        clicked = Some(p.id);
                    }
                });
            });
        if clicked.is_some() {
            self.selected = clicked;
        }
        ui.add_space(8.0);
        ui.weak(l.text("home-open-hint"));
        if ui.input(|i| i.key_pressed(Key::Enter)) && ui.ctx().memory(|m| m.focused().is_none()) {
            open = open.or(self.selected);
        }
        open
    }

    fn new_project_ui(&mut self, ctx: &Context, l: &Localizer) -> Option<ProjectId> {
        let dialog = self.new_project.as_mut()?;
        let mut submit = false;
        let mut cancel = false;
        let response = egui::Modal::new(egui::Id::unique("new-project")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading(l.text("dialog-new-project"));
            ui.add_space(8.0);
            egui::Grid::new("new-project-grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label(l.text("home-col-code"));
                    let code =
                        ui.add(egui::TextEdit::singleline(&mut dialog.code).desired_width(240.0));
                    if !code.has_focus() && dialog.code.is_empty() && dialog.name.is_empty() {
                        code.request_focus();
                    }
                    ui.end_row();
                    ui.label(l.text("home-col-name"));
                    ui.add(egui::TextEdit::singleline(&mut dialog.name).desired_width(240.0));
                    ui.end_row();
                });
            if let Some(error) = &dialog.error {
                ui.add_space(4.0);
                ui.colored_label(ERROR, error);
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                submit = ui.button(l.text("dialog-create-open")).clicked()
                    || ui.input(|i| i.key_pressed(Key::Enter));
                cancel = ui.button(l.text("dialog-cancel")).clicked();
            });
        });
        if cancel || response.should_close() {
            self.new_project = None;
            return None;
        }
        if submit { self.create(l) } else { None }
    }
}
