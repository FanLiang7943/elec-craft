//! `ec-app`: elec-craft desktop client (egui + wgpu).
//!
//! Usage: `ec-app [--db <FILE>|mysql] [--project <CODE>] [--lang <LOCALE>]`
//! or, with the multi-user server, `ec-app --server <URL> [--user <NAME>] [--project <CODE>]`.
//! Without options the start page uses the data source chosen last time.

mod app;
mod cables;
mod dialogs;
mod editor;
mod fonts;
mod home;
mod icon;
mod issues;
mod pages;
mod reports;
mod settings;
mod store;
mod symbols;
mod terminals;
mod tree;
mod widgets;
mod worksheet;
mod workspace;

use ec_i18n::Localizer;

fn option(args: &[String], names: &[&str]) -> Option<String> {
    args.iter()
        .position(|a| names.contains(&a.as_str()))
        .and_then(|i| args.get(i + 1).cloned())
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let locale = option(&args, &["--lang"])
        .or_else(|| std::env::var("EC_LANG").ok())
        .unwrap_or_else(|| ec_i18n::DEFAULT_LOCALE.to_owned());
    let l = Localizer::new(&locale, &app::resources());
    let options = app::Options {
        db: option(&args, &["--db"]),
        project: option(&args, &["--project", "-p"]),
        server: option(&args, &["--server"]).or_else(|| std::env::var("EC_SERVER").ok()),
        user: option(&args, &["--user"]),
    };
    let native = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        multisampling: app::MSAA_SAMPLES as u16,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(l.text("app-title"))
            .with_inner_size([1440.0, 900.0])
            .with_icon(std::sync::Arc::new(icon::app_icon(256))),
        ..Default::default()
    };
    eframe::run_native(
        "elec-craft",
        native,
        Box::new(|cc| Ok(Box::new(app::EcApp::new(cc, l, options)))),
    )
}
