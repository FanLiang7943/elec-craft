use std::collections::HashMap;
use std::io::Write;

use anyhow::Result;
use clap::ArgMatches;
use clap::error::ErrorKind;

use ec_command::{Command, Session};
use ec_core::{Arg, Message, kind_message_id};
use ec_i18n::Localizer;
use ec_model::{
    AttrType, CableId, CableTypeId, ConnectionId, DeviceId, Model, NodeId, ObjectKind, PinId,
    PinOwner, Placement, Project, ProjectId, SheetId, StripId, SymbolInstanceId,
};
use ec_rules::{check, designation, lookup, numbering, potential};
use ec_store::Store;
use ec_store_mysql::MySqlStore;
use ec_store_sqlite::SqliteStore;

use crate::{CliError, cli, demo, output};

/// Parses `args` and executes the command, writing results to `out`.
pub fn run(l: &Localizer, args: Vec<String>, out: &mut dyn Write) -> Result<()> {
    let matches = match cli::build(l).try_get_matches_from(args) {
        Ok(m) => m,
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::DisplayHelp
                    | ErrorKind::DisplayVersion
                    | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
            ) =>
        {
            write!(out, "{}", e.render())?;
            return Ok(());
        }
        Err(e) => return Err(cli::usage_error(&e).into()),
    };
    let db = global(&matches, "db").unwrap_or_else(|| cli::DEFAULT_DB.to_owned());
    let mut store = open_store(&db)?;
    let Some((name, sub)) = matches.subcommand() else {
        return Ok(());
    };
    if name == "project" {
        return project(l, store.as_mut(), sub, out);
    }
    if name == "demo" {
        let code = str_arg(sub, "code");
        let model = demo::generate(
            &code,
            &opt_arg(sub, "name").unwrap_or_else(|| "Demo".into()),
            sub.get_one::<usize>("devices").copied().unwrap_or(10_000),
            sub.get_one::<usize>("symbols").copied().unwrap_or(5_000),
        );
        store.import(&model)?;
        let text = l.tr(
            "cli-demo-created",
            &[
                ("code", code.into()),
                ("devices", model.devices.len().into()),
                ("symbols", model.symbol_instances.len().into()),
            ],
        );
        writeln!(out, "{text}")?;
        return Ok(());
    }
    let project = select_project(store.as_ref(), global(&matches, "project"))?;
    let (model, history) = store.load(project.id)?;
    let mut ctx = Ctx {
        l,
        store,
        session: Session::new(model, history),
        out,
    };
    ctx.dispatch(name, sub)
}

/// Value of a global option given at any command level (the innermost wins).
fn global(matches: &ArgMatches, id: &str) -> Option<String> {
    let mut value = None;
    let mut current = Some(matches);
    while let Some(m) = current {
        if (m.value_source(id) == Some(clap::parser::ValueSource::CommandLine) || value.is_none())
            && let Some(v) = m.get_one::<String>(id)
        {
            value = Some(v.clone());
        }
        current = m.subcommand().map(|(_, sub)| sub);
    }
    value
}

/// Opens the SQLite file `db`, or the MySQL database when `db` is `mysql`.
///
/// The MySQL connection URL comes from `EC_MYSQL_URL` or the file `mysql.url`
/// in the current directory, so that credentials never appear on the command line.
fn open_store(db: &str) -> Result<Box<dyn Store>> {
    if db != cli::MYSQL_DB {
        return Ok(Box::new(SqliteStore::open(db)?));
    }
    let url = std::env::var("EC_MYSQL_URL")
        .ok()
        .or_else(|| {
            std::fs::read_to_string("mysql.url")
                .ok()
                .map(|s| s.trim().to_owned())
        })
        .filter(|s| !s.is_empty())
        .ok_or_else(|| CliError(Message::new("cli-error-no-mysql-url")))?;
    Ok(Box::new(MySqlStore::connect(&url)?))
}

fn select_project(store: &dyn Store, code: Option<String>) -> Result<Project> {
    match code {
        Some(code) => Ok(store.project_by_code(&code)?),
        None => {
            let mut projects = store.projects()?;
            if projects.len() == 1 {
                Ok(projects.remove(0))
            } else {
                Err(CliError(Message::new("cli-error-no-project")).into())
            }
        }
    }
}

fn str_arg(m: &ArgMatches, id: &str) -> String {
    opt_arg(m, id).unwrap_or_default()
}

/// Value of an argument; `None` if absent or not defined for this command.
fn opt_arg(m: &ArgMatches, id: &str) -> Option<String> {
    m.try_get_one::<String>(id).ok().flatten().cloned()
}

fn list_arg(m: &ArgMatches, id: &str) -> Vec<String> {
    opt_arg(m, id)
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Parses `x,y;x,y;…` into points.
fn parse_points(text: &str) -> Result<Vec<[f32; 2]>> {
    text.split(';')
        .filter(|p| !p.trim().is_empty())
        .map(|p| {
            let (x, y) = p.split_once(',').unwrap_or((p, ""));
            match (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                (Ok(x), Ok(y)) => Ok([x, y]),
                _ => Err(CliError(Message::new("cli-error-points").arg("points", text)).into()),
            }
        })
        .collect()
}

fn number(value: Option<f64>) -> String {
    value.map(|v| v.to_string()).unwrap_or_default()
}

fn kind_term(kind: ObjectKind) -> Arg {
    Arg::Term(kind_message_id(kind.key()))
}

fn project(
    l: &Localizer,
    store: &mut dyn Store,
    m: &ArgMatches,
    out: &mut dyn Write,
) -> Result<()> {
    match m.subcommand() {
        Some(("create", m)) => {
            let code = str_arg(m, "code");
            if code.trim().is_empty() {
                return Err(ec_core::Error::InvalidValue {
                    field: "code",
                    value: code,
                }
                .into());
            }
            store.create_project(&Project {
                id: ProjectId::generate(),
                rev: 1,
                code: code.clone(),
                name: str_arg(m, "name"),
            })?;
            writeln!(
                out,
                "{}",
                l.tr("cli-project-created", &[("code", code.into())])
            )?;
        }
        Some(("list", _)) => {
            let rows: Vec<Vec<String>> = store
                .projects()?
                .into_iter()
                .map(|p| vec![p.code, p.name])
                .collect();
            write_table(l, out, &["cli-col-code", "cli-col-name"], &rows)?;
        }
        _ => {}
    }
    Ok(())
}

fn write_table(
    l: &Localizer,
    out: &mut dyn Write,
    header_ids: &[&str],
    rows: &[Vec<String>],
) -> Result<()> {
    if rows.is_empty() {
        writeln!(out, "{}", l.text("cli-empty"))?;
    } else {
        let headers: Vec<String> = header_ids.iter().map(|id| l.text(id)).collect();
        output::table(out, &headers, rows)?;
    }
    Ok(())
}

/// Display labels of potentials: the user-assigned name(s) or `#<n>`.
fn potential_labels(
    model: &Model,
) -> (Vec<(String, potential::Potential)>, HashMap<PinId, String>) {
    let labels = potential::labels(model);
    (labels.potentials, labels.by_pin)
}

struct Ctx<'a> {
    l: &'a Localizer,
    store: Box<dyn Store>,
    session: Session,
    out: &'a mut dyn Write,
}

impl Ctx<'_> {
    fn model(&self) -> &Model {
        self.session.model()
    }

    fn exec(&mut self, command: Command) -> Result<()> {
        let work = self.session.execute(command)?;
        let project = self.model().project.id;
        self.store.commit(project, &work)?;
        Ok(())
    }

    fn say(&mut self, id: &str, args: &[(&'static str, Arg)]) -> Result<()> {
        let text = self.l.tr(id, args);
        writeln!(self.out, "{text}")?;
        Ok(())
    }

    fn created(&mut self, kind: ObjectKind, designation: String) -> Result<()> {
        self.say(
            "cli-created",
            &[
                ("kind", kind_term(kind)),
                ("designation", designation.into()),
            ],
        )
    }

    fn updated(&mut self, kind: ObjectKind, designation: String) -> Result<()> {
        self.say(
            "cli-updated",
            &[
                ("kind", kind_term(kind)),
                ("designation", designation.into()),
            ],
        )
    }

    fn table(&mut self, header_ids: &[&str], rows: &[Vec<String>]) -> Result<()> {
        write_table(self.l, self.out, header_ids, rows)
    }

    fn placement(&self, m: &ArgMatches) -> Result<Placement> {
        let model = self.model();
        let node = |id: &str, aspect| -> Result<Option<NodeId>> {
            opt_arg(m, id)
                .map(|d| lookup::node(model, &d, Some(aspect)))
                .transpose()
                .map_err(Into::into)
        };
        Ok(Placement {
            function: node("function", ec_model::Aspect::Function)?,
            location: node("location", ec_model::Aspect::Location)?,
            product: node("product", ec_model::Aspect::Product)?,
        })
    }

    fn connection(&self, from: &str, to: &str) -> Result<ConnectionId> {
        let model = self.model();
        let (a, b) = (lookup::pin(model, from)?, lookup::pin(model, to)?);
        model
            .connections
            .values()
            .find(|c| (c.from == a && c.to == b) || (c.from == b && c.to == a))
            .map(|c| c.id)
            .ok_or_else(|| {
                ec_core::Error::NotFound {
                    kind: ObjectKind::Connection.key(),
                    id: format!("{from} {to}"),
                }
                .into()
            })
    }

    fn dispatch(&mut self, name: &str, m: &ArgMatches) -> Result<()> {
        let sub = m.subcommand();
        match (name, sub) {
            ("node", Some((cmd, m))) => self.node(cmd, m),
            ("article", Some((cmd, m))) => self.article(cmd, m),
            ("attribute", Some((cmd, m))) => self.attribute(cmd, m),
            ("device", Some((cmd, m))) => self.device(cmd, m),
            ("strip", Some((cmd, m))) => self.strip(cmd, m),
            ("terminal", Some((cmd, m))) => self.terminal(cmd, m),
            ("cable-type", Some((cmd, m))) => self.cable_type(cmd, m),
            ("cable", Some((cmd, m))) => self.cable(cmd, m),
            ("connection", Some((cmd, m))) => self.connection_cmd(cmd, m),
            ("potential", Some((cmd, m))) => self.potential(cmd, m),
            ("pin", Some(("list", _))) => self.pin_list(),
            ("connect", _) => self.connect(m),
            ("disconnect", _) => {
                let (from, to) = (str_arg(m, "from"), str_arg(m, "to"));
                let id = self.connection(&from, &to)?;
                self.exec(Command::Delete {
                    target: ec_model::ObjectRef::new(ObjectKind::Connection, id.as_uuid()),
                })?;
                self.say(
                    "cli-disconnected",
                    &[("from", from.into()), ("to", to.into())],
                )
            }
            ("delete", _) => {
                let wanted = str_arg(m, "designation");
                let target = lookup::any(self.model(), &wanted)?;
                self.exec(Command::Delete { target })?;
                self.say(
                    "cli-deleted",
                    &[
                        ("kind", kind_term(target.kind)),
                        ("designation", wanted.into()),
                    ],
                )
            }
            ("check", _) => self.check(),
            ("sheet", Some((cmd, m))) => self.sheet(cmd, m),
            ("place", _) => self.place(m),
            ("symbol", Some((cmd, m))) => self.symbol(cmd, m),
            ("wire", Some((cmd, m))) => self.wire(cmd, m),
            ("library", Some((cmd, m))) => self.library(cmd, m),
            ("report", _) => self.report(m),
            ("export", Some(("visio", m))) => self.export_visio(m),
            ("export", Some(("pdf", m))) => self.export_pdf(m),
            ("undo", _) => {
                let label = self
                    .session
                    .history()
                    .done
                    .last()
                    .map(|e| e.command.label_id());
                let work = self.session.undo()?;
                let project = self.model().project.id;
                self.store.commit(project, &work)?;
                let command = self.l.text(label.unwrap_or_default());
                self.say("cli-undone", &[("command", command.into())])
            }
            ("redo", _) => {
                let label = self
                    .session
                    .history()
                    .undone
                    .last()
                    .map(|e| e.command.label_id());
                let work = self.session.redo()?;
                let project = self.model().project.id;
                self.store.commit(project, &work)?;
                let command = self.l.text(label.unwrap_or_default());
                self.say("cli-redone", &[("command", command.into())])
            }
            ("history", _) => self.history(),
            _ => Ok(()),
        }
    }

    fn node(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        match cmd {
            "add" => {
                let aspect = ec_model::Aspect::from_key(&str_arg(m, "aspect"))
                    .unwrap_or(ec_model::Aspect::Function);
                let parent = opt_arg(m, "parent")
                    .map(|p| lookup::node(self.model(), &p, Some(aspect)))
                    .transpose()?;
                let id = NodeId::generate();
                self.exec(Command::CreateNode {
                    id,
                    aspect,
                    code: str_arg(m, "code"),
                    parent,
                    description: str_arg(m, "description"),
                })?;
                let d = designation::node(self.model(), id);
                self.created(ObjectKind::Node, d)
            }
            "list" => {
                let model = self.model();
                let mut rows: Vec<Vec<String>> = model
                    .nodes
                    .values()
                    .map(|n| {
                        vec![
                            designation::node(model, n.id),
                            self.l.text(&format!("aspect-{}", n.aspect.key())),
                            n.description.clone(),
                        ]
                    })
                    .collect();
                rows.sort_by(|a, b| designation::natural_cmp(&a[0], &b[0]));
                self.table(
                    &[
                        "cli-col-designation",
                        "cli-col-aspect",
                        "cli-col-description",
                    ],
                    &rows,
                )
            }
            _ => Ok(()),
        }
    }

    fn article(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        match cmd {
            "add" => {
                let part_number = str_arg(m, "part-number");
                self.exec(Command::CreateArticle {
                    id: ec_model::ArticleId::generate(),
                    part_number: part_number.clone(),
                    manufacturer: str_arg(m, "manufacturer"),
                    description: str_arg(m, "description"),
                    pin_names: list_arg(m, "pins"),
                })?;
                self.created(ObjectKind::Article, part_number)
            }
            "list" => {
                let rows: Vec<Vec<String>> = self
                    .model()
                    .articles
                    .values()
                    .map(|a| {
                        vec![
                            a.part_number.clone(),
                            a.manufacturer.clone(),
                            a.description.clone(),
                            a.pin_names.join(", "),
                        ]
                    })
                    .collect();
                self.table(
                    &[
                        "cli-col-part-number",
                        "cli-col-manufacturer",
                        "cli-col-description",
                        "cli-col-pins",
                    ],
                    &rows,
                )
            }
            _ => Ok(()),
        }
    }

    fn attribute(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        match cmd {
            "define" => {
                let key = str_arg(m, "key");
                self.exec(Command::DefineAttribute {
                    id: ec_model::AttributeDefId::generate(),
                    key: key.clone(),
                    value_type: AttrType::from_key(&str_arg(m, "type")).unwrap_or(AttrType::Text),
                    unit: opt_arg(m, "unit"),
                    description: str_arg(m, "description"),
                })?;
                self.created(ObjectKind::AttributeDef, key)
            }
            "list" => {
                let rows: Vec<Vec<String>> = self
                    .model()
                    .attribute_defs
                    .values()
                    .map(|d| {
                        vec![
                            d.key.clone(),
                            self.l.text(type_term(d.value_type)),
                            d.unit.clone().unwrap_or_default(),
                            d.description.clone(),
                        ]
                    })
                    .collect();
                self.table(
                    &[
                        "cli-col-key",
                        "cli-col-type",
                        "cli-col-unit",
                        "cli-col-description",
                    ],
                    &rows,
                )
            }
            _ => Ok(()),
        }
    }

    fn device(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        match cmd {
            "add" => {
                let placement = self.placement(m)?;
                let mut tag = str_arg(m, "tag");
                if m.get_flag("auto-number") {
                    tag = numbering::next_device_tag(self.model(), &placement, &tag);
                }
                let article = opt_arg(m, "article")
                    .map(|pn| {
                        self.model()
                            .article_by_part_number(&pn)
                            .map(|a| a.id)
                            .ok_or(ec_core::Error::NotFound {
                                kind: ObjectKind::Article.key(),
                                id: pn,
                            })
                    })
                    .transpose()?;
                let id = DeviceId::generate();
                self.exec(Command::CreateDevice {
                    id,
                    tag,
                    placement,
                    article,
                    description: str_arg(m, "description"),
                })?;
                let d = designation::device(self.model(), &self.model().devices[&id]);
                self.created(ObjectKind::Device, d)
            }
            "list" => {
                let model = self.model();
                let mut rows: Vec<Vec<String>> = model
                    .devices
                    .values()
                    .map(|d| {
                        vec![
                            designation::device(model, d),
                            d.article
                                .and_then(|a| model.articles.get(&a))
                                .map(|a| a.part_number.clone())
                                .unwrap_or_default(),
                            d.description.clone(),
                            model.pins_of(PinOwner::Device(d.id)).count().to_string(),
                        ]
                    })
                    .collect();
                rows.sort_by(|a, b| designation::natural_cmp(&a[0], &b[0]));
                self.table(
                    &[
                        "cli-col-designation",
                        "cli-col-article",
                        "cli-col-description",
                        "cli-col-pins",
                    ],
                    &rows,
                )
            }
            "show" => self.device_show(&str_arg(m, "device")),
            "rename" => {
                let device = lookup::device(self.model(), &str_arg(m, "device"))?;
                self.exec(Command::RenameDevice {
                    device,
                    tag: str_arg(m, "tag"),
                })?;
                let d = designation::device(self.model(), &self.model().devices[&device]);
                self.updated(ObjectKind::Device, d)
            }
            "add-pin" => {
                let device = lookup::device(self.model(), &str_arg(m, "device"))?;
                let id = PinId::generate();
                self.exec(Command::AddPin {
                    id,
                    device,
                    name: str_arg(m, "name"),
                })?;
                let d = designation::pin(self.model(), &self.model().pins[&id]);
                self.created(ObjectKind::Pin, d)
            }
            "set" => {
                let device = lookup::device(self.model(), &str_arg(m, "device"))?;
                let key = str_arg(m, "key");
                let def = self.model().attribute_def(&key).cloned().ok_or_else(|| {
                    ec_core::Error::NotFound {
                        kind: ObjectKind::AttributeDef.key(),
                        id: key.clone(),
                    }
                })?;
                let value = opt_arg(m, "value")
                    .map(|v| {
                        def.value_type.parse(&v).ok_or_else(|| {
                            CliError(
                                Message::new("cli-error-attribute-value")
                                    .arg("value", v.as_str())
                                    .arg("key", key.as_str())
                                    .term("type", type_term(def.value_type)),
                            )
                        })
                    })
                    .transpose()?;
                self.exec(Command::SetAttribute { device, key, value })?;
                let d = designation::device(self.model(), &self.model().devices[&device]);
                self.updated(ObjectKind::Device, d)
            }
            _ => Ok(()),
        }
    }

    fn device_show(&mut self, wanted: &str) -> Result<()> {
        let model = self.model();
        let id = lookup::device(model, wanted)?;
        let device = &model.devices[&id];
        let (_, labels) = potential_labels(model);
        let fields = vec![
            vec![
                self.l.text("cli-col-designation"),
                designation::device(model, device),
            ],
            vec![
                self.l.text("cli-col-article"),
                device
                    .article
                    .and_then(|a| model.articles.get(&a))
                    .map(|a| a.part_number.clone())
                    .unwrap_or_default(),
            ],
            vec![
                self.l.text("cli-col-description"),
                device.description.clone(),
            ],
        ];
        let attributes: Vec<Vec<String>> = device
            .attributes
            .iter()
            .map(|(k, v)| {
                let unit = model
                    .attribute_def(k)
                    .and_then(|d| d.unit.clone())
                    .unwrap_or_default();
                vec![k.clone(), v.to_string(), unit]
            })
            .collect();
        let pins: Vec<Vec<String>> = model
            .pins_of(PinOwner::Device(id))
            .map(|p| {
                vec![
                    designation::pin(model, p),
                    labels.get(&p.id).cloned().unwrap_or_default(),
                ]
            })
            .collect();
        for row in fields {
            writeln!(self.out, "{}: {}", row[0], row[1])?;
        }
        writeln!(self.out)?;
        self.table(
            &["cli-col-key", "cli-col-value", "cli-col-unit"],
            &attributes,
        )?;
        writeln!(self.out)?;
        self.table(&["cli-col-pin", "cli-col-potential"], &pins)
    }

    fn strip(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        match cmd {
            "add" => {
                let id = StripId::generate();
                self.exec(Command::CreateStrip {
                    id,
                    tag: str_arg(m, "tag"),
                    placement: self.placement(m)?,
                    description: str_arg(m, "description"),
                })?;
                let d = designation::strip(self.model(), &self.model().strips[&id]);
                self.created(ObjectKind::Strip, d)
            }
            "list" => {
                let model = self.model();
                let mut rows: Vec<Vec<String>> = model
                    .strips
                    .values()
                    .map(|s| {
                        vec![
                            designation::strip(model, s),
                            model.terminals_of(s.id).len().to_string(),
                            s.description.clone(),
                        ]
                    })
                    .collect();
                rows.sort_by(|a, b| designation::natural_cmp(&a[0], &b[0]));
                self.table(
                    &[
                        "cli-col-designation",
                        "cli-col-terminals",
                        "cli-col-description",
                    ],
                    &rows,
                )
            }
            "show" => {
                let model = self.model();
                let strip = lookup::strip(model, &str_arg(m, "strip"))?;
                let (_, labels) = potential_labels(model);
                let rows: Vec<Vec<String>> = model
                    .terminals_of(strip)
                    .into_iter()
                    .map(|t| {
                        let pins: Vec<_> = model.pins_of(PinOwner::Terminal(t.id)).collect();
                        let potential = pins
                            .iter()
                            .find_map(|p| labels.get(&p.id).cloned())
                            .unwrap_or_default();
                        let targets: Vec<String> = pins
                            .iter()
                            .flat_map(|p| {
                                model.connections_of(p.id).map(|c| {
                                    let other = if c.from == p.id { c.to } else { c.from };
                                    format!(
                                        "{} → {}",
                                        p.name,
                                        designation::pin(model, &model.pins[&other])
                                    )
                                })
                            })
                            .collect();
                        vec![
                            designation::terminal(model, t),
                            t.bridge.map(|b| b.to_string()).unwrap_or_default(),
                            potential,
                            targets.join(", "),
                        ]
                    })
                    .collect();
                self.table(
                    &[
                        "cli-col-terminal",
                        "cli-col-bridge",
                        "cli-col-potential",
                        "cli-col-connected-to",
                    ],
                    &rows,
                )
            }
            "allocate" => {
                let strip = lookup::strip(self.model(), &str_arg(m, "strip"))?;
                let connections = match (opt_arg(m, "from"), opt_arg(m, "to")) {
                    (Some(from), Some(to)) => vec![self.connection(&from, &to)?],
                    _ => ec_rules::allocation::candidates(self.model(), strip),
                };
                let d = designation::strip(self.model(), &self.model().strips[&strip]);
                if connections.is_empty() {
                    return self.say("cli-allocate-none", &[("strip", d.into())]);
                }
                let count = connections.len();
                self.exec(Command::AllocateTerminals { strip, connections })?;
                self.say(
                    "cli-allocated",
                    &[("count", count.into()), ("strip", d.into())],
                )
            }
            "add-terminals" => {
                let strip = lookup::strip(self.model(), &str_arg(m, "strip"))?;
                let count = m.get_one::<u32>("count").copied().unwrap_or(0);
                let slots = numbering::next_terminal_slots(self.model(), strip, count);
                self.exec(Command::AddTerminals { strip, count })?;
                let d = designation::strip(self.model(), &self.model().strips[&strip]);
                let first = slots.first().map(|s| s.0.clone()).unwrap_or_default();
                let last = slots.last().map(|s| s.0.clone()).unwrap_or_default();
                self.say(
                    "cli-terminals-added",
                    &[
                        ("count", count.into()),
                        ("strip", d.into()),
                        ("first", first.into()),
                        ("last", last.into()),
                    ],
                )
            }
            "renumber" => {
                let strip = lookup::strip(self.model(), &str_arg(m, "strip"))?;
                let start = m.get_one::<u32>("start").copied().unwrap_or(1);
                self.exec(Command::RenumberTerminals { strip, start })?;
                let d = designation::strip(self.model(), &self.model().strips[&strip]);
                self.say("cli-terminals-renumbered", &[("strip", d.into())])
            }
            _ => Ok(()),
        }
    }

    fn terminal(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        let terminal = lookup::terminal(self.model(), &str_arg(m, "terminal"))?;
        let command = match cmd {
            "bridge" => Command::SetBridge {
                terminal,
                bridge: m.get_one::<u32>("group").copied(),
            },
            "rename" => Command::RenameTerminal {
                terminal,
                name: str_arg(m, "name"),
            },
            "move" => Command::MoveTerminal {
                terminal,
                position: m.get_one::<u32>("position").copied().unwrap_or(0),
            },
            _ => return Ok(()),
        };
        self.exec(command)?;
        let d = designation::terminal(self.model(), &self.model().terminals[&terminal]);
        self.updated(ObjectKind::Terminal, d)
    }

    fn cable_type_arg(&self, m: &ArgMatches) -> Result<Option<CableTypeId>> {
        Ok(opt_arg(m, "type")
            .map(|name| {
                self.model().cable_type_by_name(&name).map(|t| t.id).ok_or(
                    ec_core::Error::NotFound {
                        kind: ObjectKind::CableType.key(),
                        id: name,
                    },
                )
            })
            .transpose()?)
    }

    fn cable_type(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        match cmd {
            "add" => {
                let name = str_arg(m, "name");
                self.exec(Command::CreateCableType {
                    id: CableTypeId::generate(),
                    name: name.clone(),
                    cross_section_mm2: m.get_one::<f64>("cross-section").copied(),
                    shielded: m.get_flag("shielded"),
                    core_names: list_arg(m, "cores"),
                })?;
                self.created(ObjectKind::CableType, name)
            }
            "list" => {
                let rows: Vec<Vec<String>> = self
                    .model()
                    .cable_types
                    .values()
                    .map(|t| {
                        vec![
                            t.name.clone(),
                            number(t.cross_section_mm2),
                            self.l.text(if t.shielded { "cli-yes" } else { "cli-no" }),
                            t.core_names.join(", "),
                        ]
                    })
                    .collect();
                self.table(
                    &[
                        "cli-col-name",
                        "cli-col-cross-section",
                        "cli-col-shielded",
                        "cli-col-cores",
                    ],
                    &rows,
                )
            }
            _ => Ok(()),
        }
    }

    fn cable(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        match cmd {
            "add" => {
                let cable_type = self.cable_type_arg(m)?;
                let id = CableId::generate();
                self.exec(Command::CreateCable {
                    id,
                    tag: str_arg(m, "tag"),
                    placement: self.placement(m)?,
                    cable_type,
                    length_m: m.get_one::<f64>("length").copied(),
                })?;
                let d = designation::cable(self.model(), &self.model().cables[&id]);
                self.created(ObjectKind::Cable, d)
            }
            "list" => {
                let model = self.model();
                let mut rows: Vec<Vec<String>> = model
                    .cables
                    .values()
                    .map(|c| {
                        let cores: Vec<_> = model.cores_of(c.id).collect();
                        let used = cores
                            .iter()
                            .filter(|k| model.connections.values().any(|x| x.core == Some(k.id)))
                            .count();
                        vec![
                            designation::cable(model, c),
                            c.cable_type
                                .and_then(|t| model.cable_types.get(&t))
                                .map(|t| t.name.clone())
                                .unwrap_or_default(),
                            number(c.length_m),
                            format!("{used}/{}", cores.len()),
                        ]
                    })
                    .collect();
                rows.sort_by(|a, b| designation::natural_cmp(&a[0], &b[0]));
                self.table(
                    &[
                        "cli-col-designation",
                        "cli-col-type",
                        "cli-col-length",
                        "cli-col-cores-used",
                    ],
                    &rows,
                )
            }
            "show" => {
                let model = self.model();
                let cable = lookup::cable(model, &str_arg(m, "cable"))?;
                let labels = potential::labels(model);
                let rows: Vec<Vec<String>> = model
                    .cores_of(cable)
                    .map(|core| {
                        let carried = model.connections.values().find(|c| c.core == Some(core.id));
                        let pin = |p: PinId| designation::pin(model, &model.pins[&p]);
                        vec![
                            core.name.clone(),
                            carried.map(|c| pin(c.from)).unwrap_or_default(),
                            carried.map(|c| pin(c.to)).unwrap_or_default(),
                            carried
                                .and_then(|c| labels.of_pin(c.from))
                                .unwrap_or_default()
                                .to_owned(),
                        ]
                    })
                    .collect();
                self.table(
                    &[
                        "cli-col-core",
                        "cli-col-from",
                        "cli-col-to",
                        "cli-col-potential",
                    ],
                    &rows,
                )
            }
            "edit" => {
                let cable = lookup::cable(self.model(), &str_arg(m, "cable"))?;
                let current = &self.model().cables[&cable];
                let (current_type, current_length) = (current.cable_type, current.length_m);
                let cable_type = match opt_arg(m, "type") {
                    Some(_) => self.cable_type_arg(m)?,
                    None => current_type,
                };
                let length_m = m.get_one::<f64>("length").copied().or(current_length);
                self.exec(Command::UpdateCable {
                    cable,
                    cable_type,
                    length_m,
                })?;
                let d = designation::cable(self.model(), &self.model().cables[&cable]);
                self.updated(ObjectKind::Cable, d)
            }
            _ => Ok(()),
        }
    }

    fn connect(&mut self, m: &ArgMatches) -> Result<()> {
        let (from, to) = (str_arg(m, "from"), str_arg(m, "to"));
        let model = self.model();
        let from_pin = lookup::pin(model, &from)?;
        let to_pin = lookup::pin(model, &to)?;
        let core = opt_arg(m, "core")
            .map(|c| lookup::core(model, &c))
            .transpose()?;
        self.exec(Command::Connect {
            id: ConnectionId::generate(),
            from: from_pin,
            to: to_pin,
            core,
            cross_section_mm2: m.get_one::<f64>("cross-section").copied(),
            color: opt_arg(m, "color"),
        })?;
        self.say("cli-connected", &[("from", from.into()), ("to", to.into())])
    }

    fn connection_cmd(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        match cmd {
            "list" => {
                let model = self.model();
                let (_, labels) = potential_labels(model);
                let rows: Vec<Vec<String>> = model
                    .connections
                    .values()
                    .map(|c| {
                        vec![
                            designation::pin(model, &model.pins[&c.from]),
                            designation::pin(model, &model.pins[&c.to]),
                            c.core
                                .and_then(|k| model.cores.get(&k))
                                .map(|k| designation::core(model, k))
                                .unwrap_or_default(),
                            number(c.cross_section_mm2),
                            c.color.clone().unwrap_or_default(),
                            labels.get(&c.from).cloned().unwrap_or_default(),
                        ]
                    })
                    .collect();
                self.table(
                    &[
                        "cli-col-from",
                        "cli-col-to",
                        "cli-col-core",
                        "cli-col-cross-section",
                        "cli-col-color",
                        "cli-col-potential",
                    ],
                    &rows,
                )
            }
            "core" => {
                let (from, to) = (str_arg(m, "from"), str_arg(m, "to"));
                let connection = self.connection(&from, &to)?;
                let core_name = opt_arg(m, "core");
                let core = core_name
                    .as_ref()
                    .map(|c| lookup::core(self.model(), c))
                    .transpose()?;
                self.exec(Command::AssignCore { connection, core })?;
                match core_name {
                    Some(core) => self.say(
                        "cli-core-assigned",
                        &[
                            ("core", core.into()),
                            ("from", from.into()),
                            ("to", to.into()),
                        ],
                    ),
                    None => self.say(
                        "cli-core-cleared",
                        &[("from", from.into()), ("to", to.into())],
                    ),
                }
            }
            _ => Ok(()),
        }
    }

    fn potential(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        match cmd {
            "list" => {
                let model = self.model();
                let (potentials, _) = potential_labels(model);
                let rows: Vec<Vec<String>> = potentials
                    .iter()
                    .map(|(label, p)| {
                        vec![
                            label.clone(),
                            p.connections.len().to_string(),
                            p.pins
                                .iter()
                                .map(|pin| designation::pin(model, &model.pins[pin]))
                                .collect::<Vec<_>>()
                                .join(", "),
                        ]
                    })
                    .collect();
                self.table(
                    &["cli-col-potential", "cli-col-connections", "cli-col-pins"],
                    &rows,
                )
            }
            "name" => {
                let wanted = str_arg(m, "pin");
                let pin = lookup::pin(self.model(), &wanted)?;
                let name = opt_arg(m, "name");
                self.exec(Command::NamePotential {
                    pin,
                    name: name.clone(),
                })?;
                match name {
                    Some(name) => self.say(
                        "cli-potential-named",
                        &[("pin", wanted.into()), ("name", name.into())],
                    ),
                    None => self.say("cli-potential-unnamed", &[("pin", wanted.into())]),
                }
            }
            _ => Ok(()),
        }
    }

    fn pin_list(&mut self) -> Result<()> {
        let model = self.model();
        let (_, labels) = potential_labels(model);
        let mut rows: Vec<Vec<String>> = model
            .pins
            .values()
            .map(|p| {
                vec![
                    designation::pin(model, p),
                    labels.get(&p.id).cloned().unwrap_or_default(),
                ]
            })
            .collect();
        rows.sort_by(|a, b| designation::natural_cmp(&a[0], &b[0]));
        self.table(&["cli-col-pin", "cli-col-potential"], &rows)
    }

    fn check(&mut self) -> Result<()> {
        let mut issues: Vec<String> = check::run(self.model())
            .iter()
            .map(|i| self.l.localize(i))
            .collect();
        issues.extend(
            ec_schematic::check::run(self.model())
                .iter()
                .map(|i| self.l.localize(i)),
        );
        if issues.is_empty() {
            return self.say("cli-check-ok", &[]);
        }
        self.say("cli-check-issues", &[("count", issues.len().into())])?;
        for text in &issues {
            writeln!(self.out, "  - {text}")?;
        }
        Ok(())
    }

    fn sheet_by_number(&self, number: u32) -> Result<SheetId> {
        self.model()
            .sheet_by_number(number)
            .map(|s| s.id)
            .ok_or_else(|| {
                ec_core::Error::NotFound {
                    kind: ObjectKind::Sheet.key(),
                    id: number.to_string(),
                }
                .into()
            })
    }

    fn sheet(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        match cmd {
            "add" => {
                let number = m.get_one::<u32>("number").copied().unwrap_or(1);
                let function = opt_arg(m, "function")
                    .map(|d| lookup::node(self.model(), &d, Some(ec_model::Aspect::Function)))
                    .transpose()?;
                self.exec(Command::CreateSheet {
                    id: SheetId::generate(),
                    number,
                    title: str_arg(m, "title"),
                    function,
                    width_mm: m
                        .get_one::<f32>("width")
                        .copied()
                        .unwrap_or(ec_schematic::A3_WIDTH),
                    height_mm: m
                        .get_one::<f32>("height")
                        .copied()
                        .unwrap_or(ec_schematic::A3_HEIGHT),
                    columns: m
                        .get_one::<u32>("columns")
                        .copied()
                        .unwrap_or(ec_schematic::DEFAULT_COLUMNS),
                })?;
                self.say("cli-sheet-created", &[("number", number.into())])
            }
            "list" => {
                let model = self.model();
                let rows: Vec<Vec<String>> = model
                    .sheets_in_order()
                    .into_iter()
                    .map(|s| {
                        vec![
                            s.number.to_string(),
                            s.title.clone(),
                            s.function
                                .map(|f| designation::node(model, f))
                                .unwrap_or_default(),
                            model.instances_on(s.id).count().to_string(),
                            model.wires_on(s.id).count().to_string(),
                        ]
                    })
                    .collect();
                self.table(
                    &[
                        "cli-col-number",
                        "cli-col-title",
                        "cli-col-function",
                        "cli-col-symbols",
                        "cli-col-wires",
                    ],
                    &rows,
                )
            }
            "show" => {
                let sheet =
                    self.sheet_by_number(m.get_one::<u32>("number").copied().unwrap_or(1))?;
                self.sheet_show(sheet)
            }
            "edit" => {
                let number = m.get_one::<u32>("number").copied().unwrap_or(1);
                let id = self.sheet_by_number(number)?;
                let current = self.model().sheets[&id].clone();
                let function = match opt_arg(m, "function") {
                    Some(d) if d.is_empty() => None,
                    Some(d) => Some(lookup::node(
                        self.model(),
                        &d,
                        Some(ec_model::Aspect::Function),
                    )?),
                    None => current.function,
                };
                let new_number = m.get_one::<u32>("new-number").copied().unwrap_or(number);
                self.exec(Command::UpdateSheet {
                    sheet: id,
                    number: new_number,
                    title: opt_arg(m, "title").unwrap_or(current.title),
                    function,
                })?;
                self.say("cli-sheet-updated", &[("number", new_number.into())])
            }
            "delete" => {
                let number = m.get_one::<u32>("number").copied().unwrap_or(1);
                let id = self.sheet_by_number(number)?;
                self.exec(Command::Delete {
                    target: ec_model::ObjectRef::new(ObjectKind::Sheet, id.as_uuid()),
                })?;
                self.say("cli-sheet-deleted", &[("number", number.into())])
            }
            _ => Ok(()),
        }
    }

    fn sheet_show(&mut self, sheet: SheetId) -> Result<()> {
        let model = self.model();
        let l = self.l;
        let mut symbols: Vec<Vec<String>> = model
            .instances_on(sheet)
            .map(|i| {
                let references = match i.role {
                    ec_model::SymbolRole::Main => ec_schematic::contact_images(model, i)
                        .iter()
                        .map(|c| format!("{} {}", c.pins, c.location))
                        .collect::<Vec<_>>()
                        .join("; "),
                    ec_model::SymbolRole::Auxiliary => ec_schematic::main_location(model, i)
                        .map(|loc| loc.to_string())
                        .unwrap_or_default(),
                };
                let pins: Vec<String> = i
                    .pins
                    .iter()
                    .map(|p| {
                        p.and_then(|p| model.pins.get(&p))
                            .map(|p| p.name.clone())
                            .unwrap_or_else(|| "?".into())
                    })
                    .collect();
                vec![
                    model
                        .devices
                        .get(&i.device)
                        .map(|d| designation::device(model, d))
                        .unwrap_or_default(),
                    i.symbol.clone(),
                    l.text(match i.role {
                        ec_model::SymbolRole::Main => "cli-role-main",
                        ec_model::SymbolRole::Auxiliary => "cli-role-auxiliary",
                    }),
                    format!("{}, {}  {}°", i.x, i.y, i.rotation),
                    ec_schematic::location(model, i)
                        .map(|loc| loc.to_string())
                        .unwrap_or_default(),
                    pins.join(" "),
                    references,
                ]
            })
            .collect();
        symbols.sort_by(|a, b| designation::natural_cmp(&a[0], &b[0]));
        let end_text = |end: &ec_model::WireEnd, wire: &ec_model::Wire| -> String {
            match end {
                ec_model::WireEnd::Pin { instance, index } => model
                    .symbol_instances
                    .get(instance)
                    .and_then(|i| i.pins.get(*index as usize).copied().flatten())
                    .and_then(|p| model.pins.get(&p))
                    .map(|p| designation::pin(model, p))
                    .unwrap_or_default(),
                ec_model::WireEnd::OffSheet { .. } => ec_schematic::off_sheet_target(model, wire)
                    .map(|t| format!("→ {t}"))
                    .unwrap_or_else(|| "→ ?".into()),
            }
        };
        let wires: Vec<Vec<String>> = model
            .wires_on(sheet)
            .map(|w| vec![end_text(&w.from, w), end_text(&w.to, w)])
            .collect();
        self.table(
            &[
                "cli-col-designation",
                "cli-col-symbol",
                "cli-col-role",
                "cli-col-position",
                "cli-col-location",
                "cli-col-pins",
                "cli-col-cross-reference",
            ],
            &symbols,
        )?;
        writeln!(self.out)?;
        self.table(&["cli-col-from", "cli-col-to"], &wires)
    }

    fn place(&mut self, m: &ArgMatches) -> Result<()> {
        let sheet = self.sheet_by_number(m.get_one::<u32>("number").copied().unwrap_or(1))?;
        let symbol_name = str_arg(m, "symbol");
        let x = m.get_one::<f32>("x").copied().unwrap_or(0.0);
        let y = m.get_one::<f32>("y").copied().unwrap_or(0.0);
        let rotation: u16 = str_arg(m, "rotation").parse().unwrap_or(0);
        let id = SymbolInstanceId::generate();
        let place = |device| Command::PlaceSymbol {
            id,
            sheet,
            device,
            symbol: symbol_name.clone(),
            x,
            y,
            rotation,
        };
        let command = match opt_arg(m, "device") {
            Some(d) => place(lookup::device(self.model(), &d)?),
            None => {
                let letters = self
                    .model()
                    .symbol(&symbol_name)
                    .map(|s| s.letter_code.clone())
                    .unwrap_or_default();
                let placement = Placement {
                    function: self.model().sheets[&sheet].function,
                    ..Placement::default()
                };
                let device = DeviceId::generate();
                Command::Batch {
                    commands: vec![
                        Command::CreateDevice {
                            id: device,
                            tag: numbering::next_device_tag(self.model(), &placement, &letters),
                            placement,
                            article: None,
                            description: String::new(),
                        },
                        place(device),
                    ],
                }
            }
        };
        self.exec(command)?;
        let model = self.model();
        let instance = &model.symbol_instances[&id];
        let d = designation::device(model, &model.devices[&instance.device]);
        let location = ec_schematic::location(model, instance)
            .map(|loc| loc.to_string())
            .unwrap_or_default();
        self.say(
            "cli-symbol-placed",
            &[("designation", d.into()), ("location", location.into())],
        )
    }

    fn report(&mut self, m: &ArgMatches) -> Result<()> {
        use ec_report::{Format, ReportKind};
        let kind = ReportKind::from_key(&str_arg(m, "kind")).unwrap_or(ReportKind::Bom);
        let output = opt_arg(m, "output");
        let format = match (opt_arg(m, "format"), &output) {
            (Some(f), _) => Format::from_extension(&f),
            (None, Some(file)) => Some(
                std::path::Path::new(file)
                    .extension()
                    .and_then(|e| e.to_str())
                    .and_then(Format::from_extension)
                    .ok_or_else(|| {
                        CliError(Message::new("cli-error-report-format").arg("file", file.as_str()))
                    })?,
            ),
            (None, None) => None,
        };
        let l = self.l;
        let report = ec_report::build(self.model(), kind);
        let Some(file) = output else {
            return match format {
                None => {
                    for (i, section) in report.sections.iter().enumerate() {
                        if i > 0 {
                            writeln!(self.out)?;
                        }
                        if let Some(heading) = &section.heading {
                            writeln!(self.out, "{}", heading.display(l))?;
                        }
                        let rows: Vec<Vec<String>> = section
                            .rows
                            .iter()
                            .map(|r| r.iter().map(|c| c.display(l)).collect())
                            .collect();
                        output::table(self.out, &report.headers(l), &rows)?;
                    }
                    Ok(())
                }
                Some(Format::Csv) => Ok(write!(self.out, "{}", ec_report::to_csv(&report, l))?),
                Some(_) => Err(CliError(Message::new("cli-error-report-output")).into()),
            };
        };
        let format = format.unwrap_or(Format::Csv);
        let font = match format {
            Format::Pdf => Some(
                ec_report::font::pdf_font_path()
                    .and_then(|path| std::fs::read(path).ok())
                    .ok_or(ec_report::ReportError::InvalidFont)
                    .and_then(|data| ec_report::PdfFont::new(data, 0))?,
            ),
            _ => None,
        };
        let bytes = ec_report::export(&report, l, format, font.as_ref())?;
        std::fs::write(&file, bytes).map_err(|e| {
            CliError(
                Message::new("cli-error-file")
                    .arg("file", file.as_str())
                    .arg("detail", e.to_string()),
            )
        })?;
        self.say(
            "cli-report-written",
            &[
                ("report", report.title(l).into()),
                ("rows", report.row_count().into()),
                ("file", file.into()),
            ],
        )
    }

    fn export_pdf(&mut self, m: &ArgMatches) -> Result<()> {
        let model = self.model();
        let sheets: Vec<ec_model::SheetId> = match m.get_many::<u32>("sheet") {
            None => model.sheets_in_order().iter().map(|s| s.id).collect(),
            Some(numbers) => numbers
                .map(|n| {
                    model
                        .sheets
                        .values()
                        .find(|s| s.number == *n)
                        .map(|s| s.id)
                        .ok_or_else(|| ec_core::Error::NotFound {
                            kind: "sheet",
                            id: n.to_string(),
                        })
                })
                .collect::<std::result::Result<_, _>>()?,
        };
        let font = ec_report::font::pdf_font_path()
            .and_then(|path| std::fs::read(path).ok())
            .ok_or(ec_report::ReportError::InvalidFont)
            .and_then(|data| ec_report::PdfFont::new(data, 0))?;
        let bytes = ec_report::sheets_to_pdf(model, &sheets, &font)?;
        let file = str_arg(m, "output");
        std::fs::write(&file, bytes).map_err(|e| {
            CliError(
                Message::new("cli-error-file")
                    .arg("file", file.as_str())
                    .arg("detail", e.to_string()),
            )
        })?;
        self.say(
            "cli-pdf-written",
            &[("pages", sheets.len().into()), ("file", file.into())],
        )
    }

    fn export_visio(&mut self, m: &ArgMatches) -> Result<()> {
        let mut content = ec_io_visio::VisioContent {
            sheets: m.get_flag("sheets"),
            terminals: m.get_flag("terminals"),
            cables: m.get_flag("cables"),
        };
        if !(content.sheets || content.terminals || content.cables) {
            content = ec_io_visio::VisioContent::ALL;
        }
        let file = str_arg(m, "output");
        let drawing = ec_io_visio::build(self.model(), content, self.l);
        let bytes = ec_io_visio::to_vsdx(&drawing)?;
        let pages = drawing.pages.len();
        std::fs::write(&file, bytes).map_err(|e| {
            CliError(
                Message::new("cli-error-file")
                    .arg("file", file.as_str())
                    .arg("detail", e.to_string()),
            )
        })?;
        self.say(
            "cli-visio-written",
            &[("pages", pages.into()), ("file", file.into())],
        )
    }

    fn library(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        let model = self.model();
        let l = self.l;
        match cmd {
            "list" => {
                let rows: Vec<Vec<String>> = model
                    .symbol_names()
                    .into_iter()
                    .filter_map(|name| {
                        let symbol = model.symbol(&name)?;
                        let source = match (
                            model.symbol_def_by_name(&name).is_some(),
                            ec_symbol::get(&name).is_some(),
                        ) {
                            (true, true) => "cli-source-override",
                            (true, false) => "cli-source-project",
                            _ => "cli-source-builtin",
                        };
                        let used = model
                            .symbol_instances
                            .values()
                            .filter(|i| i.symbol == name)
                            .count();
                        Some(vec![
                            name.clone(),
                            l.text(source),
                            symbol.letter_code.clone(),
                            symbol
                                .pins
                                .iter()
                                .map(|p| p.name.as_str())
                                .collect::<Vec<_>>()
                                .join(" "),
                            used.to_string(),
                        ])
                    })
                    .collect();
                self.table(
                    &[
                        "cli-col-name",
                        "cli-col-source",
                        "cli-col-letter-code",
                        "cli-col-pins",
                        "cli-col-used",
                    ],
                    &rows,
                )
            }
            "show" => {
                let name = str_arg(m, "name");
                let symbol =
                    model
                        .symbol(&name)
                        .cloned()
                        .ok_or_else(|| ec_core::Error::NotFound {
                            kind: ObjectKind::SymbolDef.key(),
                            id: name.clone(),
                        })?;
                let rows: Vec<Vec<String>> = symbol
                    .pins
                    .iter()
                    .map(|p| {
                        vec![
                            p.name.clone(),
                            format!("{}, {}", p.position.x, p.position.y),
                            l.text(match p.direction {
                                ec_symbol::Direction::Up => "cli-direction-up",
                                ec_symbol::Direction::Down => "cli-direction-down",
                                ec_symbol::Direction::Left => "cli-direction-left",
                                ec_symbol::Direction::Right => "cli-direction-right",
                            }),
                        ]
                    })
                    .collect();
                self.say(
                    "cli-symbol-summary",
                    &[
                        ("name", symbol.name.as_str().into()),
                        ("code", symbol.letter_code.as_str().into()),
                        ("shapes", symbol.shapes.len().into()),
                    ],
                )?;
                self.table(
                    &["cli-col-pin", "cli-col-position", "cli-col-direction"],
                    &rows,
                )
            }
            "export" => {
                let symbols: Vec<ec_symbol::Symbol> = if m.get_flag("all") {
                    model
                        .symbol_names()
                        .iter()
                        .filter_map(|n| model.symbol(n).cloned())
                        .collect()
                } else {
                    model
                        .symbol_defs
                        .values()
                        .map(|d| d.symbol.clone())
                        .collect()
                };
                let file = str_arg(m, "file");
                std::fs::write(&file, ec_symbol::write_library(&symbols)).map_err(|e| {
                    CliError(
                        Message::new("cli-error-file")
                            .arg("file", file.as_str())
                            .arg("detail", e.to_string()),
                    )
                })?;
                self.say(
                    "cli-library-exported",
                    &[("count", symbols.len().into()), ("file", file.into())],
                )
            }
            "import" => {
                let file = str_arg(m, "file");
                let text = std::fs::read_to_string(&file).map_err(|e| {
                    CliError(
                        Message::new("cli-error-file")
                            .arg("file", file.as_str())
                            .arg("detail", e.to_string()),
                    )
                })?;
                let symbols = ec_symbol::read_library(&text).map_err(|e| {
                    CliError(match e {
                        ec_symbol::LibraryError::Format(_) => {
                            Message::new("cli-error-library-format").arg("file", file.as_str())
                        }
                        ec_symbol::LibraryError::Version(v) => {
                            Message::new("cli-error-library-version").arg("version", v)
                        }
                    })
                })?;
                let commands: Vec<Command> = symbols
                    .into_iter()
                    .map(|symbol| Command::SaveSymbol {
                        id: model
                            .symbol_def_by_name(&symbol.name)
                            .map_or_else(ec_model::SymbolDefId::generate, |d| d.id),
                        symbol,
                    })
                    .collect();
                let count = commands.len();
                if count > 0 {
                    self.exec(Command::Batch { commands })?;
                }
                self.say(
                    "cli-library-imported",
                    &[("count", count.into()), ("file", file.into())],
                )
            }
            "delete" => {
                let name = str_arg(m, "name");
                let id = model
                    .symbol_def_by_name(&name)
                    .map(|d| d.id)
                    .ok_or_else(|| ec_core::Error::NotFound {
                        kind: ObjectKind::SymbolDef.key(),
                        id: name.clone(),
                    })?;
                self.exec(Command::Delete {
                    target: ec_model::ObjectRef::new(ObjectKind::SymbolDef, id.as_uuid()),
                })?;
                self.say(
                    "cli-deleted",
                    &[
                        ("kind", kind_term(ObjectKind::SymbolDef)),
                        ("designation", name.into()),
                    ],
                )
            }
            _ => Ok(()),
        }
    }

    fn instance(&self, m: &ArgMatches) -> Result<SymbolInstanceId> {
        let model = self.model();
        let wanted = str_arg(m, "device");
        let device = lookup::device(model, &wanted)?;
        let sheet = m.get_one::<u32>("sheet").copied();
        let symbol = opt_arg(m, "symbol");
        let found: Vec<SymbolInstanceId> = model
            .instances_of(device)
            .filter(|i| {
                sheet.is_none_or(|n| model.sheets.get(&i.sheet).is_some_and(|s| s.number == n))
            })
            .filter(|i| symbol.as_ref().is_none_or(|s| &i.symbol == s))
            .map(|i| i.id)
            .collect();
        match found.as_slice() {
            [one] => Ok(*one),
            [] => Err(ec_core::Error::NotFound {
                kind: ObjectKind::SymbolInstance.key(),
                id: wanted,
            }
            .into()),
            _ => Err(CliError(
                Message::new("cli-error-symbol-ambiguous").arg("device", wanted.as_str()),
            )
            .into()),
        }
    }

    fn symbol(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        let instance = self.instance(m)?;
        let wanted = str_arg(m, "device");
        match cmd {
            "move" => {
                self.exec(Command::MoveSymbol {
                    instance,
                    x: m.get_one::<f32>("x").copied().unwrap_or(0.0),
                    y: m.get_one::<f32>("y").copied().unwrap_or(0.0),
                })?;
                self.updated(ObjectKind::SymbolInstance, wanted)
            }
            "rotate" => {
                self.exec(Command::RotateSymbol {
                    instance,
                    rotation: str_arg(m, "rotation").parse().unwrap_or(0),
                })?;
                self.updated(ObjectKind::SymbolInstance, wanted)
            }
            "delete" => {
                self.exec(Command::Delete {
                    target: ec_model::ObjectRef::new(
                        ObjectKind::SymbolInstance,
                        instance.as_uuid(),
                    ),
                })?;
                self.say(
                    "cli-deleted",
                    &[
                        ("kind", kind_term(ObjectKind::SymbolInstance)),
                        ("designation", wanted.into()),
                    ],
                )
            }
            _ => Ok(()),
        }
    }

    fn wire(&mut self, cmd: &str, m: &ArgMatches) -> Result<()> {
        let (from, to) = (str_arg(m, "from"), str_arg(m, "to"));
        match cmd {
            "draw" => {
                let model = self.model();
                let drawn = |wanted: &str| -> Result<ec_command::PinRef> {
                    let pin = lookup::pin(model, wanted)?;
                    model
                        .pin_shown_at(pin)
                        .map(|(i, index)| ec_command::PinRef {
                            instance: i.id,
                            index,
                        })
                        .ok_or_else(|| {
                            CliError(Message::new("cli-error-pin-not-drawn").arg("pin", wanted))
                                .into()
                        })
                };
                let (a, b) = (drawn(&from)?, drawn(&to)?);
                self.exec(Command::DrawWire {
                    id: ec_model::WireId::generate(),
                    second_id: ec_model::WireId::generate(),
                    connection: ConnectionId::generate(),
                    from: a,
                    to: b,
                })?;
                self.say(
                    "cli-wire-drawn",
                    &[("from", from.into()), ("to", to.into())],
                )
            }
            "delete" => {
                let connection = self.connection(&from, &to)?;
                let commands: Vec<Command> = self
                    .model()
                    .wires_of(connection)
                    .map(|w| Command::Delete {
                        target: ec_model::ObjectRef::new(ObjectKind::Wire, w.id.as_uuid()),
                    })
                    .collect();
                if commands.is_empty() {
                    return Err(ec_core::Error::NotFound {
                        kind: ObjectKind::Wire.key(),
                        id: format!("{from} {to}"),
                    }
                    .into());
                }
                self.exec(Command::Batch { commands })?;
                self.say(
                    "cli-wire-deleted",
                    &[("from", from.into()), ("to", to.into())],
                )
            }
            "route" => {
                let connection = self.connection(&from, &to)?;
                let wires: Vec<ec_model::WireId> =
                    self.model().wires_of(connection).map(|w| w.id).collect();
                let [wire] = wires[..] else {
                    return Err(CliError(
                        Message::new("cli-error-wire-not-unique")
                            .arg("from", from.as_str())
                            .arg("to", to.as_str()),
                    )
                    .into());
                };
                let vertices = match opt_arg(m, "points") {
                    Some(points) => parse_points(&points)?,
                    None => Vec::new(),
                };
                self.exec(Command::SetWireVertices { wire, vertices })?;
                self.say(
                    "cli-wire-routed",
                    &[("from", from.into()), ("to", to.into())],
                )
            }
            "draw-missing" => {
                let commands: Vec<Command> = ec_schematic::undrawn_connections(self.model())
                    .into_iter()
                    .map(|u| Command::DrawWire {
                        id: ec_model::WireId::generate(),
                        second_id: ec_model::WireId::generate(),
                        connection: u.connection,
                        from: ec_command::PinRef {
                            instance: u.from.0,
                            index: u.from.1,
                        },
                        to: ec_command::PinRef {
                            instance: u.to.0,
                            index: u.to.1,
                        },
                    })
                    .collect();
                let count = commands.len();
                if count > 0 {
                    self.exec(Command::Batch { commands })?;
                }
                self.say("cli-wires-drawn", &[("count", count.into())])
            }
            _ => Ok(()),
        }
    }

    fn history(&mut self) -> Result<()> {
        let history = self.session.history();
        let done = history.done.iter().map(|e| (e, "cli-state-done"));
        let undone = history.undone.iter().rev().map(|e| (e, "cli-state-undone"));
        let rows: Vec<Vec<String>> = done
            .chain(undone)
            .enumerate()
            .map(|(i, (entry, state))| {
                vec![
                    (i + 1).to_string(),
                    self.l.text(entry.command.label_id()),
                    self.l.text(state),
                ]
            })
            .collect();
        self.table(
            &["cli-col-number", "cli-col-command", "cli-col-state"],
            &rows,
        )
    }
}

fn type_term(value_type: AttrType) -> &'static str {
    match value_type {
        AttrType::Text => "type-text",
        AttrType::Integer => "type-integer",
        AttrType::Real => "type-real",
        AttrType::Boolean => "type-boolean",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources;

    struct Cli {
        l: Localizer,
        db: String,
        _dir: tempfile::TempDir,
    }

    impl Cli {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let db = dir.path().join("test.ecdb").to_string_lossy().into_owned();
            Self {
                l: Localizer::new("en-US", &resources()),
                db,
                _dir: dir,
            }
        }

        fn run(&self, line: &str) -> Result<String> {
            let mut args = vec!["ec-cli".to_owned(), "--db".to_owned(), self.db.clone()];
            args.extend(line.split_whitespace().map(str::to_owned));
            let mut out = Vec::new();
            run(&self.l, args, &mut out)?;
            Ok(String::from_utf8(out).unwrap())
        }

        fn ok(&self, line: &str) -> String {
            self.run(line)
                .unwrap_or_else(|e| panic!("`{line}` failed: {}", crate::describe(&self.l, &e)))
        }

        fn err(&self, line: &str) -> String {
            let e = self.run(line).expect_err(line);
            crate::describe(&self.l, &e)
        }
    }

    #[test]
    fn end_to_end_scenario() {
        let cli = Cli::new();
        assert_eq!(cli.ok("project create P1 Plant"), "Created project P1.\n");
        cli.ok("node add function A1");
        cli.ok("node add location L1");
        cli.ok("article add CT-24 --pins A1,A2,13,14");
        assert_eq!(
            cli.ok("device add K --auto-number --function =A1 --location +L1 --article CT-24"),
            "Created device =A1+L1-K1.\n"
        );
        cli.ok("device add K --auto-number --function =A1 --location +L1 --article CT-24");
        cli.ok("strip add X1 --function =A1 --location +L1");
        assert_eq!(
            cli.ok("strip add-terminals =A1+L1-X1 3"),
            "Added 3 terminals to =A1+L1-X1 (1 to 3).\n"
        );
        cli.ok("terminal bridge =A1+L1-X1:1 1");
        cli.ok("terminal bridge =A1+L1-X1:2 1");
        cli.ok("cable-type add 2x1.5 --cores BK,BU --cross-section 1.5");
        cli.ok("cable add W1 --type 2x1.5 --function =A1");
        cli.ok("connect =A1+L1-K1:13 =A1+L1-X1:1:1 --core =A1-W1:BK");
        cli.ok("connect =A1+L1-K2:13 =A1+L1-X1:2:1");
        cli.ok("potential name =A1+L1-K2:13 L+");

        let potentials = cli.ok("potential list");
        assert!(potentials.contains("L+"), "{potentials}");
        assert!(potentials.contains("=A1+L1-K1:13"), "{potentials}");
        assert_eq!(potentials.lines().count(), 3, "one potential: {potentials}");
        assert!(cli.ok("cable list").contains("1/2"));
        assert_eq!(cli.ok("check"), "No issues found.\n");

        assert_eq!(cli.ok("undo"), "Undone: Name potential.\n");
        assert!(!cli.ok("potential list").contains("L+"));
        assert_eq!(cli.ok("redo"), "Redone: Name potential.\n");
        assert!(cli.ok("history").contains("Name potential"));

        assert_eq!(cli.ok("delete =A1+L1-K1"), "Deleted device =A1+L1-K1.\n");
        assert!(cli.ok("cable list").contains("0/2"));
        cli.ok("undo");
        assert!(cli.ok("cable list").contains("1/2"));
    }

    #[test]
    fn schematic_scenario() {
        let cli = Cli::new();
        cli.ok("project create P1 Plant");
        cli.ok("node add function A1");
        cli.ok("article add CT-24 --pins A1,A2,13,14");
        cli.ok("sheet add 1 --title Control --function =A1");
        cli.ok("sheet add 2 --title Signals --function =A1");
        cli.ok("device add K1 --function =A1 --article CT-24");
        assert_eq!(
            cli.ok("place 1 coil 100 140 --device =A1-K1"),
            "Placed =A1-K1 at /1.3.
"
        );
        assert_eq!(
            cli.ok("place 1 no_contact 100 80"),
            "Placed =A1-S1 at /1.3.
"
        );
        cli.ok("place 2 no_contact 120 80 --device =A1-K1");
        cli.ok("wire draw =A1-S1:14 =A1-K1:A1");
        cli.ok("wire draw =A1-K1:A2 =A1-K1:14");

        let sheet1 = cli.ok("sheet show 1");
        assert!(sheet1.contains("13-14 /2.3"), "{sheet1}");
        assert!(sheet1.contains("→ /2.3"), "{sheet1}");
        let sheet2 = cli.ok("sheet show 2");
        assert!(
            sheet2.contains("contact image") && sheet2.contains("/1.3"),
            "{sheet2}"
        );
        assert_eq!(
            cli.ok("check"),
            "No issues found.
"
        );
        assert!(cli.ok("potential list").contains("=A1-S1:14"));

        cli.ok("symbol delete =A1-S1");
        assert!(
            cli.ok("connection list").contains("=A1-S1:14"),
            "the connection is kept"
        );
        cli.ok("undo");
        cli.ok("delete =A1-K1");
        assert!(!cli.ok("sheet show 2").contains("=A1-K1"));
        cli.ok("undo");
        assert!(cli.ok("sheet show 2").contains("=A1-K1"));
        cli.ok("device add K2 --function =A1 --article CT-24");
        assert_eq!(
            cli.err("wire draw =A1-K2:A1 =A1-S1:13"),
            "Pin \"=A1-K2:A1\" is not drawn on any sheet."
        );
    }

    /// M2 acceptance: symbol placement, wiring, automatic numbering,
    /// cross-page references, contact images, project symbols, and sheets
    /// consistent with the engineering model in both directions.
    #[test]
    fn m2_acceptance() {
        let cli = Cli::new();
        cli.ok("project create M2 Acceptance");
        cli.ok("node add function A1");
        cli.ok("sheet add 1 --title Power --function =A1");
        cli.ok("sheet add 2 --title Control --function =A1");

        // Placement with automatic numbering of new devices.
        assert_eq!(
            cli.ok("place 1 coil 100 140"),
            "Placed =A1-K1 at /1.3.
"
        );
        assert_eq!(
            cli.ok("place 1 coil 180 140"),
            "Placed =A1-K2 at /1.5.
"
        );
        assert_eq!(
            cli.ok("place 1 no_contact 100 80"),
            "Placed =A1-S1 at /1.3.
"
        );

        // Contact images with IEC 60947 pin numbering and cross-references.
        cli.ok("place 2 no_contact 60 80 --device =A1-K1");
        cli.ok("place 2 nc_contact 140 80 --device =A1-K1");
        cli.ok("place 2 no_contact 220 80 --device =A1-K1");
        let sheet1 = cli.ok("sheet show 1");
        assert!(
            sheet1.contains("13-14 /2.2; 21-22 /2.4; 33-34 /2.6"),
            "{sheet1}"
        );
        assert!(cli.ok("sheet show 2").contains("/1.3"));

        // Sheet -> model: drawing a wire creates the connection and potential.
        cli.ok("wire draw =A1-S1:14 =A1-K1:A1");
        assert!(cli.ok("connection list").contains("=A1-S1:14"));
        assert!(cli.ok("potential list").contains("=A1-K1:A1"));

        // Cross-page wire: two off-sheet ends pointing at each other.
        cli.ok("wire draw =A1-K2:A1 =A1-K1:14");
        assert!(cli.ok("sheet show 1").contains("→ /2.2"));
        assert!(cli.ok("sheet show 2").contains("→ /1.5"));

        // Model -> sheet: a connection made in the model is reported until drawn.
        cli.ok("connect =A1-K1:A2 =A1-K2:A2");
        assert!(cli.ok("check").contains("is not drawn"));
        assert_eq!(
            cli.ok("wire draw-missing"),
            "Drew 1 missing wire.
"
        );
        assert_eq!(
            cli.ok("check"),
            "No issues found.
"
        );

        // Deleting graphics keeps engineering data; deleting data removes graphics.
        cli.ok("wire delete =A1-K1:A2 =A1-K2:A2");
        assert!(cli.ok("connection list").contains("=A1-K1:A2"));
        assert!(cli.ok("check").contains("is not drawn"));
        cli.ok("undo");
        cli.ok("delete =A1-K2");
        assert!(!cli.ok("sheet show 1").contains("=A1-K2"));
        assert!(!cli.ok("connection list").contains("=A1-K2"));
        cli.ok("undo");
        assert!(cli.ok("sheet show 1").contains("=A1-K2"));
        assert_eq!(
            cli.ok("check"),
            "No issues found.
"
        );

        // Moving, rotating and re-routing keep wires attached.
        cli.ok("symbol move =A1-K2 220 140");
        cli.ok("symbol rotate =A1-S1 90");
        cli.ok("wire route =A1-S1:14 =A1-K1:A1 --points 104,110;100,110");
        assert_eq!(
            cli.ok("check"),
            "No issues found.
"
        );

        // Project symbols from a library file are placed like built-in ones.
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("lib.json");
        let mut lamp = ec_symbol::get("coil").unwrap().clone();
        lamp.name = "lamp".into();
        lamp.letter_code = "P".into();
        std::fs::write(&file, ec_symbol::write_library(&[lamp])).unwrap();
        cli.ok(&format!("library import {}", file.display()));
        assert_eq!(
            cli.ok("place 2 lamp 300 140"),
            "Placed =A1-P1 at /2.8.
"
        );

        // Sheets can be renumbered; cross-references follow.
        cli.ok("sheet edit 2 --new-number 7");
        assert!(cli.ok("sheet show 1").contains("13-14 /7.2"));
        assert_eq!(
            cli.ok("check"),
            "No issues found.
"
        );
    }

    /// A pump station: contactor and fuse in the cabinet (+L1), motor and
    /// push buttons in the field (+L2), wired through terminal strip X1 and
    /// cables W1 (motor) and W2 (control). Terminals 5 and 7 are bridged to
    /// distribute +24V to both push buttons.
    fn pump_station(cli: &Cli) {
        for line in [
            "project create M3 Pump-station",
            "node add function A1",
            "node add location L1",
            "node add location L2",
            "article add CT-24 --manufacturer ACME --description Contactor-24V --pins A1,A2,1,2,3,4,5,6,13,14",
            "article add PB-NO --manufacturer ACME --description Push-button --pins 13,14",
            "article add M-3PH --manufacturer MotorCo --description Motor-4kW --pins U,V,W,PE",
            "device add K1 --function =A1 --location +L1 --article CT-24",
            "device add F1 --function =A1 --location +L1",
            "device add-pin =A1+L1-F1 1",
            "device add-pin =A1+L1-F1 2",
            "device add M1 --function =A1 --location +L2 --article M-3PH",
            "device add S1 --function =A1 --location +L2 --article PB-NO",
            "device add S2 --function =A1 --location +L2 --article PB-NO",
            "strip add X1 --function =A1 --location +L1",
            "strip add-terminals =A1+L1-X1 7",
            "terminal bridge =A1+L1-X1:5 1",
            "terminal bridge =A1+L1-X1:7 1",
            "terminal rename =A1+L1-X1:4 PE",
            "terminal move =A1+L1-X1:PE 7",
            "cable-type add 4G1.5 --cores 1,2,3,PE --cross-section 1.5",
            "cable-type add 3x0.75 --cores 1,2,3 --cross-section 0.75 --shielded",
            "cable add W1 --type 4G1.5 --function =A1 --length 25",
            "cable add W2 --type 3x0.75 --function =A1 --length 30",
            "cable edit =A1-W2 --length 32.5",
            "connect =A1+L2-M1:U =A1+L1-X1:1:1 --core =A1-W1:1",
            "connect =A1+L2-M1:V =A1+L1-X1:2:1 --core =A1-W1:2",
            "connect =A1+L2-M1:W =A1+L1-X1:3:1 --core =A1-W1:3",
            "connect =A1+L2-M1:PE =A1+L1-X1:PE:1 --core =A1-W1:PE",
            "connect =A1+L1-K1:2 =A1+L1-X1:1:2 --color BK",
            "connect =A1+L1-K1:4 =A1+L1-X1:2:2 --color BK",
            "connect =A1+L1-K1:6 =A1+L1-X1:3:2 --color BK",
            "connect =A1+L2-S1:13 =A1+L1-X1:5:1 --core =A1-W2:1",
            "connect =A1+L2-S1:14 =A1+L1-X1:6:1 --core =A1-W2:2",
            "connect =A1+L2-S2:13 =A1+L1-X1:7:1 --core =A1-W2:3",
            "connect =A1+L1-F1:2 =A1+L1-X1:5:2 --cross-section 1 --color RD",
            "connect =A1+L1-K1:A1 =A1+L1-X1:6:2 --cross-section 1 --color RD",
            "potential name =A1+L1-F1:2 +24V",
        ] {
            cli.ok(line);
        }
    }

    fn golden_path(kind: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/reports")
            .join(format!("{kind}.csv"))
    }

    /// M3 acceptance: the four reports match their golden files and can be
    /// written as Excel and PDF.
    #[test]
    fn m3_reports_match_golden_files() {
        let cli = Cli::new();
        pump_station(&cli);
        assert_eq!(cli.ok("check"), "No issues found.\n");
        let update = std::env::var_os("EC_UPDATE_GOLDEN").is_some();
        for kind in ec_report::ReportKind::ALL {
            let csv = cli.ok(&format!("report {} --format csv", kind.key()));
            let path = golden_path(kind.key());
            if update {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, &csv).unwrap();
            }
            let golden = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
                .replace("\r\n", "\n");
            assert_eq!(
                csv,
                golden,
                "{} differs from {}",
                kind.key(),
                path.display()
            );
        }

        let dir = tempfile::tempdir().unwrap();
        let xlsx = dir.path().join("terminals.xlsx");
        assert_eq!(
            cli.ok(&format!("report terminals -o {}", xlsx.display())),
            format!("Wrote Terminal diagram (7 rows) to {}.\n", xlsx.display())
        );
        assert!(std::fs::read(&xlsx).unwrap().starts_with(b"PK"));
        if ec_report::font::pdf_font_path().is_some() {
            let pdf = dir.path().join("wiring.pdf");
            cli.ok(&format!("report wiring -o {}", pdf.display()));
            assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF-"));
        }
        let csv = dir.path().join("bom.csv");
        cli.ok(&format!("report bom -o {}", csv.display()));
        assert!(
            std::fs::read(&csv)
                .unwrap()
                .starts_with("\u{feff}".as_bytes())
        );

        assert!(cli.ok("report cables").contains("=A1-W2  3x0.75"));
        assert_eq!(
            cli.err("report bom --format pdf"),
            "Excel and PDF reports need an output file (--output)."
        );
        assert!(cli.err("report bom -o bom.txt").contains("use --format"));
    }

    #[test]
    fn visio_export_writes_selected_content() {
        let cli = Cli::new();
        pump_station(&cli);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("plant.vsdx");
        // One terminal strip and the cable page.
        assert_eq!(
            cli.ok(&format!("export visio -o {}", file.display())),
            format!(
                "Wrote a Visio drawing with 2 pages to {}.\n",
                file.display()
            )
        );
        let bytes = std::fs::read(&file).unwrap();
        assert!(bytes.starts_with(b"PK"));
        // File names are stored uncompressed in the ZIP directory.
        let has = |name: &str| bytes.windows(name.len()).any(|w| w == name.as_bytes());
        assert!(has("visio/document.xml") && has("visio/pages/page2.xml"));
        assert!(!has("visio/pages/page3.xml"));

        let cables = dir.path().join("cables.vsdx");
        assert_eq!(
            cli.ok(&format!("export visio --cables -o {}", cables.display())),
            format!(
                "Wrote a Visio drawing with 1 page to {}.\n",
                cables.display()
            )
        );
        assert!(
            cli.err(&format!("export visio --sheets -o {}", file.display()))
                .starts_with("Nothing to export")
        );
    }

    #[test]
    fn sheets_export_to_pdf() {
        if ec_report::font::pdf_font_path().is_none() {
            eprintln!("no system font found; skipping");
            return;
        }
        let cli = Cli::new();
        cli.ok("project create P1 Plant");
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sheets.pdf");
        let export = |args: &str| format!("export pdf {args} -o {}", file.display());
        assert_eq!(cli.err(&export("")), "There are no sheets to export.");
        cli.ok("sheet add 1 --title Power");
        cli.ok("sheet add 2 --title Control");
        cli.ok("place 1 coil 100 80");
        assert_eq!(
            cli.ok(&export("")),
            format!(
                "Wrote 2 sheets to {}.
",
                file.display()
            )
        );
        assert!(std::fs::read(&file).unwrap().starts_with(b"%PDF-"));
        assert_eq!(
            cli.ok(&export("--sheet 2")),
            format!(
                "Wrote 1 sheet to {}.
",
                file.display()
            )
        );
        assert_eq!(cli.err(&export("--sheet 9")), "Cannot find sheet \"9\".");
    }

    #[test]
    fn cable_cores_and_type_changes() {
        let cli = Cli::new();
        pump_station(&cli);
        let w1 = cli.ok("cable show =A1-W1");
        assert!(w1.contains("PE    =A1+L2-M1:PE  =A1+L1-X1:PE:1"), "{w1}");
        assert!(
            cli.err("cable edit =A1-W1 --type 3x0.75")
                .contains("is still in use")
        );
        cli.ok("cable add W3 --type 4G1.5 --function =A1");
        cli.ok("cable edit =A1-W3 --type 3x0.75 --length 5");
        assert!(cli.ok("cable show =A1-W3").lines().count() == 5);
        let list = cli.ok("cable list");
        let w3: Vec<&str> = list
            .lines()
            .find(|l| l.starts_with("=A1-W3"))
            .unwrap()
            .split_whitespace()
            .collect();
        assert_eq!(w3, ["=A1-W3", "3x0.75", "5", "0/3"]);
    }

    #[test]
    fn terminal_allocation_routes_field_connections() {
        let cli = Cli::new();
        for line in [
            "project create T1 Allocation",
            "node add function A1",
            "node add location L1",
            "node add location L2",
            "article add CT-24 --pins A1,A2,1,2,3,4,5,6,13,14",
            "article add M-3PH --pins U,V,W,PE",
            "device add K1 --function =A1 --location +L1 --article CT-24",
            "device add M1 --function =A1 --location +L2 --article M-3PH",
            "strip add X1 --function =A1 --location +L1",
            "strip add-terminals =A1+L1-X1 2",
            "cable-type add 4G1.5 --cores 1,2,3,PE --cross-section 1.5",
            "cable add W1 --type 4G1.5 --function =A1",
            "connect =A1+L2-M1:U =A1+L1-K1:2 --core =A1-W1:1",
            "connect =A1+L1-K1:4 =A1+L2-M1:V --core =A1-W1:2",
            "connect =A1+L2-M1:W =A1+L1-K1:6 --core =A1-W1:3",
            "connect =A1+L1-K1:A1 =A1+L1-K1:13",
        ] {
            cli.ok(line);
        }
        let potentials = cli.ok("potential list").lines().count();
        assert_eq!(
            cli.ok("strip allocate =A1+L1-X1"),
            "Routed 3 connections through =A1+L1-X1.\n"
        );
        assert_eq!(
            cli.ok("report terminals --format csv"),
            "=A1+L1-X1\n\
             External target,External core,Terminal,Bridge,Internal core,Internal target,Potential\n\
             =A1+L2-M1:U,=A1-W1:1,1,,,=A1+L1-K1:2,#2\n\
             =A1+L2-M1:V,=A1-W1:2,2,,,=A1+L1-K1:4,#3\n\
             =A1+L2-M1:W,=A1-W1:3,3,,,=A1+L1-K1:6,#4\n"
        );
        assert_eq!(cli.ok("potential list").lines().count(), potentials);
        assert_eq!(
            cli.ok("strip allocate =A1+L1-X1"),
            "No connection leaves the location of =A1+L1-X1; nothing to allocate.\n"
        );
        assert_eq!(cli.ok("check"), "No issues found.\n");
        cli.ok("undo");
        assert!(cli.ok("strip show =A1+L1-X1").lines().count() == 4);

        cli.ok("sheet add 1 --function =A1");
        cli.ok("device add K9 --function =A1 --article CT-24");
        cli.ok("place 1 coil 100 140 --device =A1-K9");
        cli.ok("place 1 no_contact 100 80 --device =A1-K9");
        cli.ok("wire draw =A1-K9:14 =A1-K9:A1");
        assert!(
            cli.err("strip allocate =A1+L1-X1 =A1-K9:14 =A1-K9:A1")
                .contains("is drawn on a sheet")
        );
    }

    #[test]
    fn errors_are_localized() {
        let cli = Cli::new();
        assert_eq!(
            cli.err("device list"),
            "No project selected. Use --project <CODE>."
        );
        cli.ok("project create P1 Plant");
        assert_eq!(cli.err("undo"), "Nothing to undo.");
        cli.ok("device add K1");
        assert_eq!(
            cli.err("device add K1"),
            "The designation \"-K1\" already exists."
        );
        assert_eq!(cli.err("device show -K9"), "Cannot find device \"-K9\".");
        assert_eq!(
            cli.err("strip add-terminals -X1 many"),
            "Invalid value \"many\" for <count>."
        );
        assert!(
            cli.err("frobnicate")
                .starts_with("Unknown command \"frobnicate\"")
        );
    }

    fn all_commands(cmd: &clap::Command) -> Vec<clap::Command> {
        let mut out = vec![cmd.clone()];
        for sub in cmd.get_subcommands() {
            out.extend(all_commands(sub));
        }
        out
    }

    #[test]
    fn help_text_is_fully_localized() {
        let l = Localizer::new("en-US", &resources());
        let mut root = cli::build(&l);
        root.build();
        for mut cmd in all_commands(&root) {
            let help = cmd.render_help().to_string();
            assert!(
                !help.contains("cli-"),
                "unresolved message ID in help of `{}`:\n{help}",
                cmd.get_name()
            );
        }
    }

    /// Every message ID quoted in the source code must exist in the en-US resources.
    #[test]
    fn referenced_message_ids_exist() {
        let l = Localizer::new("en-US", &resources());
        let sources = [
            include_str!("app.rs"),
            include_str!("cli.rs"),
            include_str!("main.rs"),
            include_str!("../../../crates/ec-core/src/error.rs"),
            include_str!("../../../crates/ec-rules/src/check.rs"),
            include_str!("../../../crates/ec-store/src/lib.rs"),
            include_str!("../../../crates/ec-command/src/command.rs"),
        ];
        let prefixes = [
            "cli-", "kind-", "field-", "type-", "aspect-", "error-", "store-", "issue-", "command-",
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
        assert!(checked > 100, "only {checked} message IDs found");
    }
}
