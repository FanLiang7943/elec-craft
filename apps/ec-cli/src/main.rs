//! `ec-cli`: command-line tool for scripting, testing and batch processing.

mod app;
mod cli;
mod demo;
mod output;

use std::process::ExitCode;

use ec_core::{Localizable, Message};
use ec_i18n::{Localizer, Resource};
use ec_store::StoreError;

/// UI text of this application, per locale.
pub const CLI_RESOURCES: &[Resource] = &[Resource {
    locale: "en-US",
    source: include_str!("../locales/en-US/cli.ftl"),
}];

/// All Fluent resources used by the CLI.
pub fn resources() -> Vec<Resource> {
    [
        CLI_RESOURCES,
        ec_report::REPORT_RESOURCES,
        ec_io_visio::VISIO_RESOURCES,
    ]
    .concat()
}

/// An error raised by the CLI itself, carrying a localizable message.
#[derive(Debug)]
pub struct CliError(pub Message);

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.id)
    }
}

impl std::error::Error for CliError {}

impl Localizable for CliError {
    fn message(&self) -> Message {
        self.0.clone()
    }
}

/// Localized text of any error produced while running a command.
pub fn describe(l: &Localizer, err: &anyhow::Error) -> String {
    if let Some(e) = err.downcast_ref::<ec_core::Error>() {
        l.localize(e)
    } else if let Some(e) = err.downcast_ref::<StoreError>() {
        l.localize(e)
    } else if let Some(e) = err.downcast_ref::<CliError>() {
        l.localize(e)
    } else if let Some(e) = err.downcast_ref::<ec_report::ReportError>() {
        l.localize(e)
    } else if let Some(e) = err.downcast_ref::<ec_io_visio::VisioError>() {
        l.localize(e)
    } else {
        err.to_string()
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let l = Localizer::new(&cli::requested_locale(&args), &resources());
    let mut out = std::io::stdout().lock();
    match app::run(&l, args, &mut out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{} {}", l.text("cli-error-prefix"), describe(&l, &err));
            ExitCode::FAILURE
        }
    }
}
