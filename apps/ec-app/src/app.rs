use std::collections::VecDeque;

use eframe::egui::{
    self, Button, CentralPanel, Context, Id, Key, KeyboardShortcut, Modifiers, Panel, Ui,
    ViewportCommand, WidgetText,
};
use eframe::egui_wgpu::RenderState;
use egui_dock::{DockArea, DockState, NodeIndex, Style, TabViewer};

use ec_i18n::{Localizer, Resource};
use ec_io_visio::VisioContent;
use ec_render_wgpu::SchematicRenderer;
use ec_report::{Format, ReportKind};

use crate::dialogs::NewKind;
use crate::editor::Tool;
use crate::fonts;
use crate::home::Home;
use crate::settings::{Mode, Settings};
use crate::workspace::Workspace;

pub const APP_RESOURCES: &[Resource] = &[Resource {
    locale: "en-US",
    source: include_str!("../locales/en-US/app.ftl"),
}];

/// All Fluent resources used by the desktop client.
pub fn resources() -> Vec<Resource> {
    [
        APP_RESOURCES,
        ec_report::REPORT_RESOURCES,
        ec_io_visio::VISIO_RESOURCES,
        ec_worksheet::WORKSHEET_RESOURCES,
        ec_protocol::PROTOCOL_RESOURCES,
        ec_client::CLIENT_RESOURCES,
    ]
    .concat()
}

/// MSAA sample count of the window surface and the schematic pipeline.
pub const MSAA_SAMPLES: u32 = 4;

const FRAME_SAMPLES: usize = 120;

const NEW_PROJECT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::N);
const OPEN_PROJECT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);
const REDO_SHIFT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
const CHECK: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::F7);
const FIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::F);

/// Command-line options of the desktop client; they override the remembered
/// start-page settings.
pub struct Options {
    pub db: Option<String>,
    pub project: Option<String>,
    /// URL of the multi-user server.
    pub server: Option<String>,
    pub user: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Pages,
    Structure,
    Schematic,
    Worksheet,
    Symbols,
    Issues,
    Terminals,
    Cables,
    Reports,
}

impl Tab {
    const ALL: [Tab; 9] = [
        Tab::Pages,
        Tab::Structure,
        Tab::Schematic,
        Tab::Symbols,
        Tab::Worksheet,
        Tab::Terminals,
        Tab::Cables,
        Tab::Reports,
        Tab::Issues,
    ];

    fn title_id(self) -> &'static str {
        match self {
            Tab::Pages => "tab-pages",
            Tab::Structure => "tab-structure",
            Tab::Schematic => "tab-schematic",
            Tab::Worksheet => "tab-worksheet",
            Tab::Symbols => "tab-symbols",
            Tab::Issues => "tab-issues",
            Tab::Terminals => "tab-terminals",
            Tab::Cables => "tab-cables",
            Tab::Reports => "tab-reports",
        }
    }
}

fn default_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Schematic, Tab::Symbols]);
    let surface = dock.main_surface_mut();
    let [main, side] = surface.split_left(NodeIndex::root(), 0.2, vec![Tab::Pages]);
    surface.split_below(side, 0.45, vec![Tab::Structure]);
    surface.split_below(
        main,
        0.68,
        vec![
            Tab::Worksheet,
            Tab::Terminals,
            Tab::Cables,
            Tab::Reports,
            Tab::Issues,
        ],
    );
    dock
}

/// Something chosen in a menu, on the toolbar or with a keyboard shortcut.
#[derive(Clone, Copy, PartialEq, Debug)]
enum MenuAction {
    NewProject,
    OpenProject,
    CloseProject,
    Export(ReportKind, Format),
    ExportVisio(VisioContent),
    /// All sheets (`false`) or the open sheet (`true`).
    ExportSheetsPdf(bool),
    Exit,
    Undo,
    Redo,
    Delete,
    Insert(NewKind),
    AllocateTerminals,
    RenumberTerminals,
    Check,
    Focus(Tab),
    Tool(Tool),
    Fit,
    ResetLayout,
    Shortcuts,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InfoWindow {
    Shortcuts,
    About,
}

enum Screen {
    Home(Box<Home>),
    Workspace(Box<Workspace>),
}

pub struct EcApp {
    l: Localizer,
    /// Start-page settings in effect (restored when a project is closed).
    settings: Settings,
    render_state: Option<RenderState>,
    gpu: Option<String>,
    font: Option<String>,
    screen: Screen,
    dock: DockState<Tab>,
    continuous_repaint: bool,
    frame_times: VecDeque<f32>,
    info: Option<InfoWindow>,
    title: String,
}

fn format_label(format: Format) -> &'static str {
    match format {
        Format::Xlsx => "reports-export-xlsx",
        Format::Pdf => "reports-export-pdf",
        Format::Csv => "reports-export-csv",
    }
}

/// A menu entry with a keyboard shortcut shown on the right.
fn item(ui: &mut Ui, enabled: bool, text: String, shortcut: Option<&KeyboardShortcut>) -> bool {
    let mut button = Button::new(text);
    if let Some(shortcut) = shortcut {
        button = button.shortcut_text(ui.ctx().format_shortcut(shortcut));
    }
    ui.add_enabled(enabled, button).clicked()
}

impl EcApp {
    pub fn new(cc: &eframe::CreationContext<'_>, l: Localizer, options: Options) -> Self {
        let font = fonts::install_cjk_fallback(&cc.egui_ctx);
        let render_state = cc.wgpu_render_state.clone();
        let gpu = render_state.as_ref().map(|rs| {
            let renderer = SchematicRenderer::new(&rs.device, rs.target_format, MSAA_SAMPLES);
            rs.renderer.write().callback_resources.insert(renderer);
            let info = rs.adapter.get_info();
            format!("{} ({:?})", info.name, info.backend)
        });
        let mut settings = Settings::load();
        if let Some(db) = options.db {
            settings.mode = Mode::Local;
            settings.db = db;
        }
        if let Some(server) = options.server {
            settings.mode = Mode::Server;
            settings.server = server;
        }
        if let Some(user) = options.user {
            settings.user = user;
        }
        let home = Home::new(settings.clone(), options.project, &l);
        Self {
            l,
            settings,
            render_state,
            gpu,
            font,
            screen: Screen::Home(Box::new(home)),
            dock: default_layout(),
            continuous_repaint: false,
            frame_times: VecDeque::with_capacity(FRAME_SAMPLES),
            info: None,
            title: String::new(),
        }
    }

    /// Closes the open project and returns to the start page.
    fn go_home(&mut self) {
        if let Screen::Workspace(ws) = &self.screen {
            let home = match ws.remote().map(|r| r.connection().clone()) {
                Some(conn) => Home::with_connection(self.settings.clone(), conn, &self.l),
                None => Home::new(self.settings.clone(), None, &self.l),
            };
            self.screen = Screen::Home(Box::new(home));
        }
    }

    fn focus(&mut self, tab: Tab) {
        if let Some(path) = self.dock.find_tab(&tab) {
            let _ = self.dock.set_active_tab(path);
            self.dock.set_focused_node_and_surface(path.node_path());
        }
    }

    fn shortcuts(&self, ctx: &Context) -> Vec<MenuAction> {
        let mut actions = Vec::new();
        let typing = ctx.memory(|m| m.focused().is_some());
        let consume = |s: &KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(s));
        if consume(&NEW_PROJECT) {
            actions.push(MenuAction::NewProject);
        }
        if consume(&OPEN_PROJECT) {
            actions.push(MenuAction::OpenProject);
        }
        if let Screen::Workspace(ws) = &self.screen
            && !typing
        {
            if ws.can_redo() && (consume(&REDO_SHIFT) || consume(&REDO)) {
                actions.push(MenuAction::Redo);
            } else if ws.can_undo() && consume(&UNDO) {
                actions.push(MenuAction::Undo);
            }
            if consume(&CHECK) {
                actions.push(MenuAction::Check);
            }
            if consume(&FIT) {
                actions.push(MenuAction::Fit);
            }
        }
        actions
    }

    fn menu_ui(&mut self, ui: &mut Ui) -> Option<MenuAction> {
        let l = &self.l;
        let mut action = None;
        let ws = match &mut self.screen {
            Screen::Workspace(ws) => Some(ws),
            Screen::Home(_) => None,
        };
        let open = ws.is_some();
        let can_edit = ws.as_ref().is_some_and(|ws| ws.can_edit());
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(l.text("menu-file"), |ui| {
                if item(ui, true, l.text("menu-new-project"), Some(&NEW_PROJECT)) {
                    action = Some(MenuAction::NewProject);
                }
                if item(ui, true, l.text("menu-open-project"), Some(&OPEN_PROJECT)) {
                    action = Some(MenuAction::OpenProject);
                }
                if item(ui, open, l.text("menu-close-project"), None) {
                    action = Some(MenuAction::CloseProject);
                }
                ui.separator();
                ui.add_enabled_ui(open, |ui| {
                    ui.menu_button(l.text("menu-export"), |ui| {
                        for kind in ReportKind::ALL {
                            ui.menu_button(l.text(kind.title_id()), |ui| {
                                for format in Format::ALL {
                                    if ui.button(l.text(format_label(format))).clicked() {
                                        action = Some(MenuAction::Export(kind, format));
                                    }
                                }
                            });
                        }
                    });
                    ui.menu_button(l.text("menu-export-sheets-pdf"), |ui| {
                        if ui.button(l.text("menu-pdf-all")).clicked() {
                            action = Some(MenuAction::ExportSheetsPdf(false));
                        }
                        if ui.button(l.text("menu-pdf-current")).clicked() {
                            action = Some(MenuAction::ExportSheetsPdf(true));
                        }
                    });
                    ui.menu_button(l.text("menu-export-visio"), |ui| {
                        let only = |sheets, terminals, cables| VisioContent {
                            sheets,
                            terminals,
                            cables,
                        };
                        for (content, id) in [
                            (VisioContent::ALL, "menu-visio-all"),
                            (only(true, false, false), "menu-visio-sheets"),
                            (only(false, true, false), "menu-visio-terminals"),
                            (only(false, false, true), "menu-visio-cables"),
                        ] {
                            if ui.button(l.text(id)).clicked() {
                                action = Some(MenuAction::ExportVisio(content));
                            }
                        }
                    });
                });
                ui.separator();
                if item(ui, true, l.text("menu-exit"), None) {
                    action = Some(MenuAction::Exit);
                }
            });
            ui.menu_button(l.text("menu-edit"), |ui| {
                let (undo, redo, delete) = ws.as_ref().map_or((false, false, false), |ws| {
                    (ws.can_undo(), ws.can_redo(), ws.delete_target().is_some())
                });
                if item(ui, undo, l.text("menu-undo"), Some(&UNDO)) {
                    action = Some(MenuAction::Undo);
                }
                if item(ui, redo, l.text("menu-redo"), Some(&REDO)) {
                    action = Some(MenuAction::Redo);
                }
                ui.separator();
                if item(ui, delete && can_edit, l.text("menu-delete"), None) {
                    action = Some(MenuAction::Delete);
                }
            });
            ui.menu_button(l.text("menu-insert"), |ui| {
                for (kind, id) in [
                    (NewKind::Sheet, "menu-insert-sheet"),
                    (NewKind::Strip, "menu-insert-strip"),
                    (NewKind::Cable, "menu-insert-cable"),
                    (NewKind::CableType, "menu-insert-cable-type"),
                ] {
                    if item(ui, can_edit, l.text(id), None) {
                        action = Some(MenuAction::Insert(kind));
                    }
                }
            });
            ui.menu_button(l.text("menu-tools"), |ui| {
                let strip = ws.as_ref().is_some_and(|ws| ws.current_strip().is_some());
                if item(ui, strip && can_edit, l.text("menu-allocate"), None) {
                    action = Some(MenuAction::AllocateTerminals);
                }
                if item(ui, strip && can_edit, l.text("menu-renumber"), None) {
                    action = Some(MenuAction::RenumberTerminals);
                }
                ui.separator();
                if item(ui, open, l.text("menu-check"), Some(&CHECK)) {
                    action = Some(MenuAction::Check);
                }
            });
            ui.menu_button(l.text("menu-view"), |ui| {
                for tab in Tab::ALL {
                    if item(ui, open, l.text(tab.title_id()), None) {
                        action = Some(MenuAction::Focus(tab));
                    }
                }
                ui.separator();
                if item(ui, open, l.text("menu-fit"), Some(&FIT)) {
                    action = Some(MenuAction::Fit);
                }
                if item(ui, open, l.text("menu-reset-layout"), None) {
                    action = Some(MenuAction::ResetLayout);
                }
                ui.separator();
                ui.menu_button(l.text("menu-diagnostics"), |ui| {
                    if let Some(ws) = ws {
                        ui.add_enabled_ui(ws.editor.gpu_available(), |ui| {
                            ui.checkbox(&mut ws.editor.cpu_reference, l.text("menu-cpu-reference"));
                        });
                    }
                    ui.checkbox(&mut self.continuous_repaint, l.text("menu-continuous"));
                });
            });
            ui.menu_button(l.text("menu-help"), |ui| {
                if item(ui, true, l.text("menu-shortcuts"), None) {
                    action = Some(MenuAction::Shortcuts);
                }
                if item(ui, true, l.text("menu-about"), None) {
                    action = Some(MenuAction::About);
                }
            });
        });
        action
    }

    fn toolbar_ui(ws: &Workspace, ui: &mut Ui, l: &Localizer) -> Option<MenuAction> {
        let mut action = None;
        ui.horizontal(|ui| {
            let format = |s: &KeyboardShortcut| ui.ctx().format_shortcut(s);
            let (undo_tip, redo_tip, fit_tip) = (format(&UNDO), format(&REDO), format(&FIT));
            if ui
                .add_enabled(ws.can_undo(), Button::new(l.text("toolbar-undo")))
                .on_hover_text(undo_tip)
                .clicked()
            {
                action = Some(MenuAction::Undo);
            }
            if ui
                .add_enabled(ws.can_redo(), Button::new(l.text("toolbar-redo")))
                .on_hover_text(redo_tip)
                .clicked()
            {
                action = Some(MenuAction::Redo);
            }
            ui.separator();
            for (tool, id) in [
                (Tool::Select, "tool-select"),
                (Tool::Place, "tool-place"),
                (Tool::Wire, "tool-wire"),
            ] {
                let enabled = tool == Tool::Select || ws.can_edit();
                if ui
                    .add_enabled(
                        enabled,
                        Button::selectable(ws.editor.tool == tool, l.text(id)),
                    )
                    .clicked()
                {
                    action = Some(MenuAction::Tool(tool));
                }
            }
            ui.separator();
            if ui
                .button(l.text("menu-fit"))
                .on_hover_text(fit_tip)
                .clicked()
            {
                action = Some(MenuAction::Fit);
            }
            ui.separator();
            if ui
                .add_enabled(ws.can_edit(), Button::new(l.text("pages-add")))
                .clicked()
            {
                action = Some(MenuAction::Insert(NewKind::Sheet));
            }
            if ui.button(l.text("menu-check")).clicked() {
                action = Some(MenuAction::Check);
            }
        });
        action
    }

    fn apply(&mut self, action: MenuAction, ctx: &Context) {
        if let Screen::Home(home) = &self.screen {
            self.settings = home.settings().clone();
        }
        match action {
            MenuAction::NewProject => {
                self.go_home();
                if let Screen::Home(home) = &mut self.screen {
                    home.show_new_project();
                }
            }
            MenuAction::OpenProject | MenuAction::CloseProject => self.go_home(),
            MenuAction::Exit => ctx.send_viewport_cmd(ViewportCommand::Close),
            MenuAction::Focus(tab) => self.focus(tab),
            MenuAction::Check => self.focus(Tab::Issues),
            MenuAction::ResetLayout => self.dock = default_layout(),
            MenuAction::Shortcuts => self.info = Some(InfoWindow::Shortcuts),
            MenuAction::About => self.info = Some(InfoWindow::About),
            _ => {
                let Screen::Workspace(ws) = &mut self.screen else {
                    return;
                };
                let l = &self.l;
                match action {
                    MenuAction::Export(kind, format) => ws.export_report(kind, format, l),
                    MenuAction::ExportVisio(content) => ws.export_visio(content, l),
                    MenuAction::ExportSheetsPdf(current) => ws.export_sheets_pdf(current, l),
                    MenuAction::Undo => ws.undo(l),
                    MenuAction::Redo => ws.redo(l),
                    MenuAction::Delete => ws.delete_selection(l),
                    MenuAction::Insert(kind) => ws.open_dialog(kind),
                    MenuAction::AllocateTerminals => ws.allocate_terminals(l),
                    MenuAction::RenumberTerminals => ws.renumber_terminals(l),
                    MenuAction::Tool(tool) => {
                        ws.editor.set_tool(tool);
                        ws.focus_tab = Some(Tab::Schematic);
                    }
                    MenuAction::Fit => {
                        ws.editor.request_fit();
                        ws.focus_tab = Some(Tab::Schematic);
                    }
                    _ => {}
                }
            }
        }
    }

    fn status_ui(&self, ui: &mut Ui) {
        let l = &self.l;
        ui.horizontal(|ui| {
            if self.continuous_repaint && !self.frame_times.is_empty() {
                let total: f32 = self.frame_times.iter().sum();
                let fps = self.frame_times.len() as f32 / total.max(f32::EPSILON);
                ui.label(l.tr("status-fps", &[("fps", f64::from(fps.round()).into())]));
                ui.separator();
            }
            match &self.screen {
                Screen::Home(home) => {
                    ui.label(home.status(l));
                }
                Screen::Workspace(ws) => ws.status_ui(ui, l),
            }
        });
    }

    fn info_ui(&mut self, ctx: &Context, frame: &eframe::Frame) {
        let Some(info) = self.info else {
            return;
        };
        let l = &self.l;
        let mut close = false;
        let response = egui::Modal::new(Id::unique("info-window")).show(ctx, |ui| {
            ui.set_min_width(420.0);
            match info {
                InfoWindow::Shortcuts => {
                    ui.heading(l.text("menu-shortcuts"));
                    ui.add_space(8.0);
                    let shortcut = |s: &KeyboardShortcut| ctx.format_shortcut(s);
                    let rows = [
                        (shortcut(&NEW_PROJECT), l.text("menu-new-project")),
                        (shortcut(&OPEN_PROJECT), l.text("menu-open-project")),
                        (shortcut(&UNDO), l.text("menu-undo")),
                        (
                            format!("{} / {}", shortcut(&REDO), shortcut(&REDO_SHIFT)),
                            l.text("menu-redo"),
                        ),
                        (shortcut(&CHECK), l.text("menu-check")),
                        (shortcut(&FIT), l.text("menu-fit")),
                        (l.text("keys-rotate"), l.text("shortcut-rotate")),
                        (l.text("keys-delete"), l.text("shortcut-delete")),
                        (l.text("keys-delete-wire"), l.text("shortcut-delete-wire")),
                        (l.text("keys-escape"), l.text("shortcut-escape")),
                        (l.text("keys-pan"), l.text("shortcut-pan")),
                        (l.text("keys-zoom"), l.text("shortcut-zoom")),
                        (l.text("keys-edit-cell"), l.text("shortcut-edit-cell")),
                    ];
                    egui::Grid::new("shortcuts")
                        .striped(true)
                        .num_columns(2)
                        .spacing([24.0, 6.0])
                        .show(ui, |ui| {
                            for (keys, text) in rows {
                                ui.strong(keys);
                                ui.label(text);
                                ui.end_row();
                            }
                        });
                }
                InfoWindow::About => {
                    ui.heading(l.text("app-title"));
                    ui.weak(l.text("app-subtitle"));
                    ui.add_space(8.0);
                    let source = match self.settings.mode {
                        Mode::Local => l.tr(
                            "about-source-local",
                            &[("db", self.settings.db.as_str().into())],
                        ),
                        Mode::Server => l.tr(
                            "about-source-server",
                            &[("url", self.settings.server.as_str().into())],
                        ),
                    };
                    let renderer = match (&self.gpu, &self.screen) {
                        (Some(_), Screen::Workspace(ws)) if ws.editor.cpu_reference => {
                            l.text("status-renderer-cpu")
                        }
                        (Some(gpu), _) => {
                            l.tr("status-renderer-gpu", &[("adapter", gpu.as_str().into())])
                        }
                        (None, _) => l.text("status-renderer-cpu"),
                    };
                    let font = match &self.font {
                        Some(path) => path.clone(),
                        None => l.text("status-no-font"),
                    };
                    let mut rows = vec![
                        (
                            l.text("about-version"),
                            env!("CARGO_PKG_VERSION").to_owned(),
                        ),
                        (l.text("about-source"), source),
                        (l.text("about-renderer"), renderer),
                        (l.text("about-font"), font),
                    ];
                    if let Screen::Workspace(ws) = &self.screen {
                        rows.push((l.text("about-triangles"), ws.triangle_count().to_string()));
                    }
                    if let Some(cpu) = frame.info().cpu_usage {
                        let ms = (f64::from(cpu) * 10_000.0).round() / 10.0;
                        rows.push((
                            l.text("about-frame"),
                            l.tr("status-frame", &[("ms", ms.into())]),
                        ));
                    }
                    egui::Grid::new("about")
                        .num_columns(2)
                        .spacing([24.0, 6.0])
                        .show(ui, |ui| {
                            for (key, value) in rows {
                                ui.strong(key);
                                ui.label(value);
                                ui.end_row();
                            }
                        });
                }
            }
            ui.add_space(12.0);
            close = ui.button(l.text("dialog-close")).clicked();
        });
        if close || response.should_close() {
            self.info = None;
        }
    }

    fn update_title(&mut self, ctx: &Context) {
        let title = match &self.screen {
            Screen::Workspace(ws) => format!("{} – {}", ws.title(), self.l.text("app-title")),
            Screen::Home(_) => self.l.text("app-title"),
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}

struct Viewer<'a> {
    ws: &'a mut Workspace,
    l: &'a Localizer,
}

impl TabViewer for Viewer<'_> {
    type Tab = Tab;

    fn id(&mut self, tab: &mut Tab) -> Id {
        Id::unique(tab.title_id())
    }

    fn title(&mut self, tab: &mut Tab) -> WidgetText {
        self.l.text(tab.title_id()).into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Tab) {
        match tab {
            Tab::Pages => self.ws.pages_ui(ui, self.l),
            Tab::Structure => self.ws.structure_ui(ui, self.l),
            Tab::Schematic => self.ws.schematic_ui(ui, self.l),
            Tab::Worksheet => self.ws.worksheet_ui(ui, self.l),
            Tab::Symbols => self.ws.symbols_ui(ui, self.l),
            Tab::Issues => self.ws.issues_ui(ui, self.l),
            Tab::Terminals => self.ws.terminals_ui(ui, self.l),
            Tab::Cables => self.ws.cables_ui(ui, self.l),
            Tab::Reports => self.ws.reports_ui(ui, self.l),
        }
    }

    fn is_closeable(&self, _tab: &Tab) -> bool {
        false
    }
}

impl eframe::App for EcApp {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let dt = ui.input(|i| i.unstable_dt);
        if self.frame_times.len() == FRAME_SAMPLES {
            self.frame_times.pop_front();
        }
        self.frame_times.push_back(dt);

        if let Screen::Workspace(ws) = &mut self.screen
            && ws.remote().is_some()
        {
            ws.poll(&self.l);
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let mut actions = self.shortcuts(&ctx);
        Panel::top("menu").show(ui, |ui| actions.extend(self.menu_ui(ui)));
        if let Screen::Workspace(ws) = &self.screen {
            let l = &self.l;
            Panel::top("toolbar").show(ui, |ui| actions.extend(Self::toolbar_ui(ws, ui, l)));
        }
        Panel::bottom("status").show(ui, |ui| self.status_ui(ui));
        let mut open = None;
        match &mut self.screen {
            Screen::Home(home) => {
                CentralPanel::default().show(ui, |ui| open = home.ui(ui, &self.l));
            }
            Screen::Workspace(ws) => {
                CentralPanel::default().show(ui, |ui| {
                    DockArea::new(&mut self.dock)
                        .style(Style::from_egui(ui.style()))
                        .show_inside(ui, &mut Viewer { ws, l: &self.l });
                });
                ws.dialog_ui(&ctx, &self.l);
            }
        }
        if let Some(id) = open
            && let Screen::Home(home) = &mut self.screen
            && let Some(ws) = home.open(id, self.render_state.clone(), &self.l)
        {
            self.settings = home.settings().clone();
            self.screen = Screen::Workspace(Box::new(ws));
            self.dock = default_layout();
        }
        for action in actions {
            self.apply(action, &ctx);
        }
        if let Screen::Workspace(ws) = &mut self.screen
            && let Some(tab) = ws.focus_tab.take()
        {
            self.focus(tab);
        }
        self.info_ui(&ctx, frame);
        self.update_title(&ctx);
        if self.continuous_repaint {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every message ID quoted in the application source exists in en-US.
    #[test]
    fn referenced_message_ids_exist() {
        let l = Localizer::new("en-US", &resources());
        let sources = [
            include_str!("app.rs"),
            include_str!("editor.rs"),
            include_str!("pages.rs"),
            include_str!("issues.rs"),
            include_str!("symbols.rs"),
            include_str!("worksheet.rs"),
            include_str!("tree.rs"),
            include_str!("workspace.rs"),
            include_str!("main.rs"),
            include_str!("terminals.rs"),
            include_str!("cables.rs"),
            include_str!("reports.rs"),
            include_str!("widgets.rs"),
            include_str!("home.rs"),
            include_str!("dialogs.rs"),
        ];
        let prefixes = [
            "app-",
            "tab-",
            "menu-",
            "canvas-",
            "tree-",
            "status-",
            "msg-",
            "tool-",
            "hint-",
            "pages-",
            "start-",
            "schematic-",
            "issues-",
            "symbols-",
            "direction-",
            "terminals-",
            "cables-",
            "reports-",
            "widget-",
            "login-",
            "role-",
            "home-",
            "dialog-",
            "toolbar-",
            "about-",
            "keys-",
            "shortcut-",
            "visio-",
            "worksheet-",
            "pdf-",
        ];
        let mut checked = 0;
        for source in sources {
            for quoted in source.split('"').skip(1).step_by(2) {
                let is_id = prefixes
                    .iter()
                    .any(|p| quoted.starts_with(p) && quoted.len() > p.len())
                    && quoted
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
                if is_id {
                    assert!(l.has(quoted), "missing message `{quoted}`");
                    checked += 1;
                }
            }
        }
        for aspect in ec_model::Aspect::ALL {
            let id = format!("tree-aspect-{}", aspect.key());
            assert!(l.has(&id), "missing message `{id}`");
        }
        for symbol in ec_symbol::library() {
            let id = format!("symbol-{}", symbol.name);
            assert!(l.has(&id), "missing message `{id}`");
        }
        assert!(checked > 100, "only {checked} message IDs found");
    }
}
