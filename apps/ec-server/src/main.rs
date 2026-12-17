//! `ec-server`: elec-craft multi-user server.
//!
//! ```text
//! ec-server serve [--db <FILE>|mysql] [--listen <ADDR>]
//! ec-server user add <NAME> [--role viewer|editor|admin] [--db ...]   (password from stdin)
//! ec-server user list [--db ...]
//! ec-server user remove <NAME> [--db ...]
//! ```

use std::io::BufRead;
use std::process::ExitCode;

use clap::{Arg, ArgMatches, Command};

use ec_i18n::Localizer;
use ec_protocol::Role;
use ec_server::{SERVER_RESOURCES, Server, hash_password, open_store};
use ec_store::UserRecord;

const DEFAULT_DB: &str = "elec-craft.ecdb";
const DEFAULT_LISTEN: &str = "127.0.0.1:7878";

fn cli(l: &Localizer) -> Command {
    let db = Arg::new("db")
        .long("db")
        .help(l.text("server-arg-db"))
        .default_value(DEFAULT_DB)
        .global(true);
    let name = Arg::new("name")
        .required(true)
        .help(l.text("server-arg-user"));
    Command::new("ec-server")
        .about(l.text("server-about"))
        .version(env!("CARGO_PKG_VERSION"))
        .subcommand_required(true)
        .arg(db)
        .subcommand(
            Command::new("serve").about(l.text("server-cmd-serve")).arg(
                Arg::new("listen")
                    .long("listen")
                    .help(l.text("server-arg-listen"))
                    .default_value(DEFAULT_LISTEN),
            ),
        )
        .subcommand(
            Command::new("user")
                .about(l.text("server-cmd-user"))
                .subcommand_required(true)
                .subcommand(
                    Command::new("add")
                        .about(l.text("server-cmd-user-add"))
                        .arg(name.clone())
                        .arg(
                            Arg::new("role")
                                .long("role")
                                .help(l.text("server-arg-role"))
                                .value_parser(["viewer", "editor", "admin"])
                                .default_value("editor"),
                        ),
                )
                .subcommand(Command::new("list").about(l.text("server-cmd-user-list")))
                .subcommand(
                    Command::new("remove")
                        .about(l.text("server-cmd-user-remove"))
                        .arg(name),
                ),
        )
}

fn read_password(l: &Localizer) -> Option<String> {
    eprintln!("{}", l.text("server-password-prompt"));
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).ok()?;
    let password = line.trim_end_matches(['\r', '\n']).to_owned();
    (!password.is_empty()).then_some(password)
}

fn run(l: &Localizer, m: &ArgMatches) -> Result<(), String> {
    let db = m.get_one::<String>("db").cloned().unwrap_or_default();
    let mut store = open_store(&db).map_err(|e| l.localize(&e))?;
    match m.subcommand() {
        Some(("serve", sm)) => {
            let listen = sm.get_one::<String>("listen").cloned().unwrap_or_default();
            if store.users().map_err(|e| l.localize(&e))?.is_empty() {
                eprintln!("{}", l.text("server-no-users"));
            }
            serve(l, Server::new(store), &listen)
        }
        Some(("user", um)) => match um.subcommand() {
            Some(("add", am)) => {
                let name = am.get_one::<String>("name").cloned().unwrap_or_default();
                let role = am
                    .get_one::<String>("role")
                    .and_then(|r| Role::from_key(r))
                    .unwrap_or(Role::Editor);
                let password = read_password(l).ok_or_else(|| l.text("server-no-password"))?;
                store
                    .put_user(&UserRecord {
                        name: name.clone(),
                        password_hash: hash_password(&password),
                        role: role.key().to_owned(),
                    })
                    .map_err(|e| l.localize(&e))?;
                println!(
                    "{}",
                    l.tr(
                        "server-user-saved",
                        &[("user", name.into()), ("role", role.key().into())]
                    )
                );
                Ok(())
            }
            Some(("list", _)) => {
                for u in store.users().map_err(|e| l.localize(&e))? {
                    println!("{}  {}", u.name, u.role);
                }
                Ok(())
            }
            Some(("remove", rm)) => {
                let name = rm.get_one::<String>("name").cloned().unwrap_or_default();
                let id = if store.delete_user(&name).map_err(|e| l.localize(&e))? {
                    "server-user-removed"
                } else {
                    "server-user-unknown"
                };
                println!("{}", l.tr(id, &[("user", name.into())]));
                Ok(())
            }
            _ => Ok(()),
        },
        _ => Ok(()),
    }
}

fn serve(l: &Localizer, server: std::sync::Arc<Server>, listen: &str) -> Result<(), String> {
    tracing_subscriber::fmt().with_target(false).init();
    let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(listen).await.map_err(|e| {
            l.tr(
                "server-bind-failed",
                &[("addr", listen.into()), ("detail", e.to_string().into())],
            )
        })?;
        tracing::info!(addr = listen, "listening");
        axum::serve(listener, ec_server::http::router(server))
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await
            .map_err(|e| e.to_string())
    })
}

fn main() -> ExitCode {
    let locale = std::env::var("EC_LANG").unwrap_or_else(|_| ec_i18n::DEFAULT_LOCALE.into());
    let resources = [SERVER_RESOURCES, ec_protocol::PROTOCOL_RESOURCES].concat();
    let l = Localizer::new(&locale, &resources);
    let matches = cli(&l).get_matches();
    match run(&l, &matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
