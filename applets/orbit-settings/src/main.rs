// SPDX-License-Identifier: GPL-3.0-only

mod app;
mod apps;
mod bluetooth;
mod cli;
mod corner_store;
mod demo;
mod desktop;
mod extras;
mod failure;
mod localize;
mod pages;
mod presets;
mod profile;
mod rules;
mod session;
mod wallpaper;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> cosmic::iced::Result {
    tracing_subscriber::fmt::init();
    let _ = tracing_log::LogTracer::init();
    tracing::info!("Starting Orbit Settings {VERSION}");

    localize::localize();
    // Orbit: with a command, act as the command line and exit.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        std::process::exit(cli::run(&args));
    }
    let settings = cosmic::app::Settings::default()
        .size(cosmic::iced::Size::new(960.0, 720.0))
        .size_limits(
            cosmic::iced::Limits::NONE
                .min_width(360.0)
                .min_height(360.0),
        );
    cosmic::app::run::<app::App>(settings, session::check())
}
