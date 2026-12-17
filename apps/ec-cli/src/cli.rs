//! Command-line definition. All help text comes from Fluent resources.

use clap::error::{ContextKind, ErrorKind};
use clap::{Arg, ArgAction, Command, value_parser};

use ec_core::Message;
use ec_i18n::Localizer;

use crate::CliError;

pub const DEFAULT_DB: &str = "elec-craft.ecdb";

/// `--db` value selecting the MySQL store.
pub const MYSQL_DB: &str = "mysql";

struct Builder<'a> {
    l: &'a Localizer,
    template: String,
}

impl Builder<'_> {
    fn cmd(&self, name: &'static str, about_id: &str) -> Command {
        Command::new(name)
            .about(self.l.text(about_id))
            .help_template(self.template.clone())
            .disable_help_flag(true)
            .subcommand_help_heading(self.l.text("cli-heading-commands"))
            .subcommand_value_name(self.l.text("cli-value-command"))
    }

    fn group(&self, name: &'static str, about_id: &str) -> Command {
        self.cmd(name, about_id)
            .subcommand_required(true)
            .arg_required_else_help(true)
    }

    fn pos(&self, name: &'static str, help_id: &str) -> Arg {
        Arg::new(name)
            .help(self.l.text(help_id))
            .help_heading(self.l.text("cli-heading-arguments"))
            .required(true)
            .allow_hyphen_values(true)
    }

    fn flag(&self, name: &'static str, help_id: &str) -> Arg {
        Arg::new(name)
            .long(name)
            .help(self.l.text(help_id))
            .help_heading(self.l.text("cli-heading-options"))
            .action(ArgAction::SetTrue)
    }

    fn opt(&self, name: &'static str, help_id: &str) -> Arg {
        self.flag(name, help_id)
            .action(ArgAction::Set)
            .allow_hyphen_values(true)
    }

    fn placement(&self, cmd: Command) -> Command {
        cmd.arg(self.opt("function", "cli-arg-function"))
            .arg(self.opt("location", "cli-arg-location"))
            .arg(self.opt("product", "cli-arg-product"))
    }
}

pub fn build(l: &Localizer) -> Command {
    let b = Builder {
        l,
        template: format!(
            "{{about-with-newline}}\n{} {{usage}}\n\n{{all-args}}",
            l.text("cli-heading-usage")
        ),
    };

    let project = b
        .group("project", "cli-cmd-project")
        .subcommand(
            b.cmd("create", "cli-cmd-project-create")
                .arg(b.pos("code", "cli-arg-project-code"))
                .arg(b.pos("name", "cli-arg-project-name")),
        )
        .subcommand(b.cmd("list", "cli-cmd-project-list"));

    let node = b
        .group("node", "cli-cmd-node")
        .subcommand(
            b.cmd("add", "cli-cmd-node-add")
                .arg(
                    b.pos("aspect", "cli-arg-aspect")
                        .value_parser(["function", "location", "product"]),
                )
                .arg(b.pos("code", "cli-arg-node-code"))
                .arg(b.opt("parent", "cli-arg-parent"))
                .arg(b.opt("description", "cli-arg-description")),
        )
        .subcommand(b.cmd("list", "cli-cmd-node-list"));

    let article = b
        .group("article", "cli-cmd-article")
        .subcommand(
            b.cmd("add", "cli-cmd-article-add")
                .arg(b.pos("part-number", "cli-arg-part-number"))
                .arg(b.opt("manufacturer", "cli-arg-manufacturer"))
                .arg(b.opt("description", "cli-arg-description"))
                .arg(b.opt("pins", "cli-arg-pins")),
        )
        .subcommand(b.cmd("list", "cli-cmd-article-list"));

    let attribute = b
        .group("attribute", "cli-cmd-attribute")
        .subcommand(
            b.cmd("define", "cli-cmd-attribute-define")
                .arg(b.pos("key", "cli-arg-attribute-key"))
                .arg(
                    b.pos("type", "cli-arg-attribute-type")
                        .value_parser(["text", "integer", "real", "boolean"]),
                )
                .arg(b.opt("unit", "cli-arg-unit"))
                .arg(b.opt("description", "cli-arg-description")),
        )
        .subcommand(b.cmd("list", "cli-cmd-attribute-list"));

    let device = b
        .group("device", "cli-cmd-device")
        .subcommand(
            b.placement(
                b.cmd("add", "cli-cmd-device-add")
                    .arg(b.pos("tag", "cli-arg-device-tag"))
                    .arg(b.opt("article", "cli-arg-article"))
                    .arg(b.opt("description", "cli-arg-description"))
                    .arg(b.flag("auto-number", "cli-arg-auto-number")),
            ),
        )
        .subcommand(b.cmd("list", "cli-cmd-device-list"))
        .subcommand(
            b.cmd("show", "cli-cmd-device-show")
                .arg(b.pos("device", "cli-arg-device")),
        )
        .subcommand(
            b.cmd("rename", "cli-cmd-device-rename")
                .arg(b.pos("device", "cli-arg-device"))
                .arg(b.pos("tag", "cli-arg-new-tag")),
        )
        .subcommand(
            b.cmd("add-pin", "cli-cmd-device-add-pin")
                .arg(b.pos("device", "cli-arg-device"))
                .arg(b.pos("name", "cli-arg-pin-name")),
        )
        .subcommand(
            b.cmd("set", "cli-cmd-device-set")
                .arg(b.pos("device", "cli-arg-device"))
                .arg(b.pos("key", "cli-arg-attribute-key"))
                .arg(b.pos("value", "cli-arg-attribute-value").required(false)),
        );

    let strip = b
        .group("strip", "cli-cmd-strip")
        .subcommand(
            b.placement(
                b.cmd("add", "cli-cmd-strip-add")
                    .arg(b.pos("tag", "cli-arg-strip-tag"))
                    .arg(b.opt("description", "cli-arg-description")),
            ),
        )
        .subcommand(b.cmd("list", "cli-cmd-strip-list"))
        .subcommand(
            b.cmd("show", "cli-cmd-strip-show")
                .arg(b.pos("strip", "cli-arg-strip")),
        )
        .subcommand(
            b.cmd("add-terminals", "cli-cmd-strip-add-terminals")
                .arg(b.pos("strip", "cli-arg-strip"))
                .arg(
                    b.pos("count", "cli-arg-count")
                        .value_parser(value_parser!(u32)),
                ),
        )
        .subcommand(
            b.cmd("allocate", "cli-cmd-strip-allocate")
                .arg(b.pos("strip", "cli-arg-strip"))
                .arg(b.pos("from", "cli-arg-from").required(false).requires("to"))
                .arg(b.pos("to", "cli-arg-to").required(false)),
        )
        .subcommand(
            b.cmd("renumber", "cli-cmd-strip-renumber")
                .arg(b.pos("strip", "cli-arg-strip"))
                .arg(
                    b.opt("start", "cli-arg-start")
                        .value_parser(value_parser!(u32))
                        .default_value("1")
                        .hide_default_value(true),
                ),
        );

    let terminal = b
        .group("terminal", "cli-cmd-terminal")
        .subcommand(
            b.cmd("bridge", "cli-cmd-terminal-bridge")
                .arg(b.pos("terminal", "cli-arg-terminal"))
                .arg(
                    b.pos("group", "cli-arg-bridge-group")
                        .required(false)
                        .value_parser(value_parser!(u32)),
                ),
        )
        .subcommand(
            b.cmd("rename", "cli-cmd-terminal-rename")
                .arg(b.pos("terminal", "cli-arg-terminal"))
                .arg(b.pos("name", "cli-arg-terminal-name")),
        )
        .subcommand(
            b.cmd("move", "cli-cmd-terminal-move")
                .arg(b.pos("terminal", "cli-arg-terminal"))
                .arg(
                    b.pos("position", "cli-arg-position")
                        .value_parser(value_parser!(u32)),
                ),
        );

    let cable_type = b
        .group("cable-type", "cli-cmd-cable-type")
        .subcommand(
            b.cmd("add", "cli-cmd-cable-type-add")
                .arg(b.pos("name", "cli-arg-cable-type-name"))
                .arg(b.opt("cores", "cli-arg-cores"))
                .arg(
                    b.opt("cross-section", "cli-arg-cross-section")
                        .value_parser(value_parser!(f64)),
                )
                .arg(b.flag("shielded", "cli-arg-shielded")),
        )
        .subcommand(b.cmd("list", "cli-cmd-cable-type-list"));

    let cable = b
        .group("cable", "cli-cmd-cable")
        .subcommand(
            b.placement(
                b.cmd("add", "cli-cmd-cable-add")
                    .arg(b.pos("tag", "cli-arg-cable-tag"))
                    .arg(b.opt("type", "cli-arg-cable-type"))
                    .arg(
                        b.opt("length", "cli-arg-length")
                            .value_parser(value_parser!(f64)),
                    ),
            ),
        )
        .subcommand(b.cmd("list", "cli-cmd-cable-list"))
        .subcommand(
            b.cmd("show", "cli-cmd-cable-show")
                .arg(b.pos("cable", "cli-arg-cable")),
        )
        .subcommand(
            b.cmd("edit", "cli-cmd-cable-edit")
                .arg(b.pos("cable", "cli-arg-cable"))
                .arg(b.opt("type", "cli-arg-cable-type"))
                .arg(
                    b.opt("length", "cli-arg-length")
                        .value_parser(value_parser!(f64)),
                ),
        );

    let report = b
        .cmd("report", "cli-cmd-report")
        .arg(
            b.pos("kind", "cli-arg-report-kind").value_parser(
                ec_report::ReportKind::ALL
                    .iter()
                    .map(|k| k.key())
                    .collect::<Vec<_>>(),
            ),
        )
        .arg(
            b.opt("format", "cli-arg-report-format").value_parser(
                ec_report::Format::ALL
                    .iter()
                    .map(|f| f.extension())
                    .collect::<Vec<_>>(),
            ),
        )
        .arg(b.opt("output", "cli-arg-report-output").short('o'));

    let export = b
        .group("export", "cli-cmd-export")
        .subcommand(
            b.cmd("pdf", "cli-cmd-export-pdf")
                .arg(
                    b.opt("output", "cli-arg-pdf-output")
                        .short('o')
                        .required(true),
                )
                .arg(
                    b.opt("sheet", "cli-arg-pdf-sheet")
                        .action(clap::ArgAction::Append)
                        .value_parser(value_parser!(u32)),
                ),
        )
        .subcommand(
            b.cmd("visio", "cli-cmd-export-visio")
                .arg(
                    b.opt("output", "cli-arg-visio-output")
                        .short('o')
                        .required(true),
                )
                .arg(b.flag("sheets", "cli-arg-visio-sheets"))
                .arg(b.flag("terminals", "cli-arg-visio-terminals"))
                .arg(b.flag("cables", "cli-arg-visio-cables")),
        );

    let connect = b
        .cmd("connect", "cli-cmd-connect")
        .arg(b.pos("from", "cli-arg-from"))
        .arg(b.pos("to", "cli-arg-to"))
        .arg(b.opt("core", "cli-arg-core"))
        .arg(
            b.opt("cross-section", "cli-arg-cross-section")
                .value_parser(value_parser!(f64)),
        )
        .arg(b.opt("color", "cli-arg-color"));

    let disconnect = b
        .cmd("disconnect", "cli-cmd-disconnect")
        .arg(b.pos("from", "cli-arg-from"))
        .arg(b.pos("to", "cli-arg-to"));

    let connection = b
        .group("connection", "cli-cmd-connection")
        .subcommand(b.cmd("list", "cli-cmd-connection-list"))
        .subcommand(
            b.cmd("core", "cli-cmd-connection-core")
                .arg(b.pos("from", "cli-arg-from"))
                .arg(b.pos("to", "cli-arg-to"))
                .arg(b.pos("core", "cli-arg-core").required(false)),
        );

    let potential = b
        .group("potential", "cli-cmd-potential")
        .subcommand(b.cmd("list", "cli-cmd-potential-list"))
        .subcommand(
            b.cmd("name", "cli-cmd-potential-name")
                .arg(b.pos("pin", "cli-arg-pin"))
                .arg(b.pos("name", "cli-arg-potential-name").required(false)),
        );

    let pin = b
        .group("pin", "cli-cmd-pin")
        .subcommand(b.cmd("list", "cli-cmd-pin-list"));

    let delete = b
        .cmd("delete", "cli-cmd-delete")
        .arg(b.pos("designation", "cli-arg-designation"));

    let sheet_number = || {
        b.pos("number", "cli-arg-sheet-number")
            .value_parser(value_parser!(u32))
    };
    let sheet = b
        .group("sheet", "cli-cmd-sheet")
        .subcommand(
            b.cmd("add", "cli-cmd-sheet-add")
                .arg(sheet_number())
                .arg(b.opt("title", "cli-arg-title"))
                .arg(b.opt("function", "cli-arg-function"))
                .arg(
                    b.opt("width", "cli-arg-width")
                        .value_parser(value_parser!(f32)),
                )
                .arg(
                    b.opt("height", "cli-arg-height")
                        .value_parser(value_parser!(f32)),
                )
                .arg(
                    b.opt("columns", "cli-arg-columns")
                        .value_parser(value_parser!(u32)),
                ),
        )
        .subcommand(b.cmd("list", "cli-cmd-sheet-list"))
        .subcommand(b.cmd("show", "cli-cmd-sheet-show").arg(sheet_number()))
        .subcommand(
            b.cmd("edit", "cli-cmd-sheet-edit")
                .arg(sheet_number())
                .arg(b.opt("title", "cli-arg-title"))
                .arg(
                    b.opt("new-number", "cli-arg-new-sheet-number")
                        .value_parser(value_parser!(u32)),
                )
                .arg(b.opt("function", "cli-arg-function")),
        )
        .subcommand(b.cmd("delete", "cli-cmd-sheet-delete").arg(sheet_number()));

    let rotation = |id: &'static str| Arg::new(id).value_parser(["0", "90", "180", "270"]);
    let place = b
        .cmd("place", "cli-cmd-place")
        .arg(sheet_number())
        .arg(b.pos("symbol", "cli-arg-symbol-name"))
        .arg(b.pos("x", "cli-arg-x").value_parser(value_parser!(f32)))
        .arg(b.pos("y", "cli-arg-y").value_parser(value_parser!(f32)))
        .arg(b.opt("device", "cli-arg-place-device"))
        .arg(
            b.opt("rotation", "cli-arg-rotation")
                .value_parser(["0", "90", "180", "270"])
                .default_value("0")
                .hide_default_value(true),
        );
    let instance = |cmd: Command| {
        cmd.arg(b.pos("device", "cli-arg-device"))
            .arg(
                b.opt("sheet", "cli-arg-symbol-sheet")
                    .value_parser(value_parser!(u32)),
            )
            .arg(b.opt("symbol", "cli-arg-symbol-filter"))
    };
    let symbol = b
        .group("symbol", "cli-cmd-symbol")
        .subcommand(
            instance(b.cmd("move", "cli-cmd-symbol-move"))
                .arg(b.pos("x", "cli-arg-x").value_parser(value_parser!(f32)))
                .arg(b.pos("y", "cli-arg-y").value_parser(value_parser!(f32))),
        )
        .subcommand(
            instance(b.cmd("rotate", "cli-cmd-symbol-rotate")).arg(
                rotation("rotation")
                    .help(l.text("cli-arg-rotation"))
                    .help_heading(l.text("cli-heading-arguments"))
                    .required(true),
            ),
        )
        .subcommand(instance(b.cmd("delete", "cli-cmd-symbol-delete")));
    let wire = b
        .group("wire", "cli-cmd-wire")
        .subcommand(
            b.cmd("draw", "cli-cmd-wire-draw")
                .arg(b.pos("from", "cli-arg-from"))
                .arg(b.pos("to", "cli-arg-to")),
        )
        .subcommand(
            b.cmd("delete", "cli-cmd-wire-delete")
                .arg(b.pos("from", "cli-arg-from"))
                .arg(b.pos("to", "cli-arg-to")),
        )
        .subcommand(
            b.cmd("route", "cli-cmd-wire-route")
                .arg(b.pos("from", "cli-arg-from"))
                .arg(b.pos("to", "cli-arg-to"))
                .arg(b.opt("points", "cli-arg-points")),
        )
        .subcommand(b.cmd("draw-missing", "cli-cmd-wire-draw-missing"));
    let library = b
        .group("library", "cli-cmd-library")
        .subcommand(b.cmd("list", "cli-cmd-library-list"))
        .subcommand(
            b.cmd("show", "cli-cmd-library-show")
                .arg(b.pos("name", "cli-arg-library-symbol")),
        )
        .subcommand(
            b.cmd("export", "cli-cmd-library-export")
                .arg(b.pos("file", "cli-arg-library-file"))
                .arg(b.flag("all", "cli-arg-library-all")),
        )
        .subcommand(
            b.cmd("import", "cli-cmd-library-import")
                .arg(b.pos("file", "cli-arg-library-file")),
        )
        .subcommand(
            b.cmd("delete", "cli-cmd-library-delete")
                .arg(b.pos("name", "cli-arg-library-symbol")),
        );
    let demo = b
        .cmd("demo", "cli-cmd-demo")
        .arg(b.pos("code", "cli-arg-project-code"))
        .arg(b.opt("name", "cli-arg-project-name"))
        .arg(
            b.opt("devices", "cli-arg-demo-devices")
                .value_parser(value_parser!(usize))
                .default_value("10000")
                .hide_default_value(true),
        )
        .arg(
            b.opt("symbols", "cli-arg-demo-symbols")
                .value_parser(value_parser!(usize))
                .default_value("5000")
                .hide_default_value(true),
        );

    b.cmd("ec-cli", "cli-about")
        .version(env!("CARGO_PKG_VERSION"))
        .disable_version_flag(true)
        .disable_help_subcommand(true)
        .subcommand_required(true)
        .arg_required_else_help(true)
        .arg(
            b.flag("help", "cli-arg-help")
                .short('h')
                .action(ArgAction::Help)
                .global(true),
        )
        .arg(
            b.flag("version", "cli-arg-version")
                .short('V')
                .action(ArgAction::Version),
        )
        .arg(
            b.opt("db", "cli-arg-db")
                .help(l.tr("cli-arg-db", &[("default", DEFAULT_DB.into())]))
                .global(true)
                .default_value(DEFAULT_DB)
                .hide_default_value(true),
        )
        .arg(b.opt("lang", "cli-arg-lang").global(true))
        .arg(b.opt("project", "cli-arg-project").short('p').global(true))
        .subcommand(project)
        .subcommand(node)
        .subcommand(article)
        .subcommand(attribute)
        .subcommand(device)
        .subcommand(strip)
        .subcommand(terminal)
        .subcommand(cable_type)
        .subcommand(cable)
        .subcommand(connect)
        .subcommand(disconnect)
        .subcommand(connection)
        .subcommand(potential)
        .subcommand(pin)
        .subcommand(delete)
        .subcommand(sheet)
        .subcommand(place)
        .subcommand(symbol)
        .subcommand(wire)
        .subcommand(library)
        .subcommand(report)
        .subcommand(export)
        .subcommand(demo)
        .subcommand(b.cmd("check", "cli-cmd-check"))
        .subcommand(b.cmd("undo", "cli-cmd-undo"))
        .subcommand(b.cmd("redo", "cli-cmd-redo"))
        .subcommand(b.cmd("history", "cli-cmd-history"))
}

/// The requested UI locale: `--lang`, then `EC_LANG`, then the default.
pub fn requested_locale(args: &[String]) -> String {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--lang" {
            if let Some(value) = iter.next() {
                return value.clone();
            }
        } else if let Some(value) = arg.strip_prefix("--lang=") {
            return value.to_owned();
        }
    }
    std::env::var("EC_LANG").unwrap_or_else(|_| ec_i18n::DEFAULT_LOCALE.to_owned())
}

fn context(err: &clap::Error, kind: ContextKind) -> String {
    err.get(kind).map(ToString::to_string).unwrap_or_default()
}

/// Converts a clap parse error into a localized error.
pub fn usage_error(err: &clap::Error) -> CliError {
    let message = match err.kind() {
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => {
            Message::new("cli-error-invalid-value")
                .arg("value", context(err, ContextKind::InvalidValue))
                .arg("arg", context(err, ContextKind::InvalidArg))
        }
        ErrorKind::UnknownArgument => Message::new("cli-error-unknown-argument")
            .arg("arg", context(err, ContextKind::InvalidArg)),
        ErrorKind::InvalidSubcommand => Message::new("cli-error-unknown-command")
            .arg("command", context(err, ContextKind::InvalidSubcommand)),
        ErrorKind::MissingRequiredArgument => Message::new("cli-error-missing-argument")
            .arg("arg", context(err, ContextKind::InvalidArg)),
        _ => Message::new("cli-error-usage").arg("detail", err.to_string().trim().to_owned()),
    };
    CliError(message)
}
