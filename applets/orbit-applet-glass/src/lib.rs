// SPDX-License-Identifier: GPL-3.0-only

mod app;
mod apps;
mod config;
mod theme_alpha;
mod localize;

pub fn run() -> cosmic::iced::Result {
    localize::localize();

    cosmic::applet::run::<app::Glass>(())
}
