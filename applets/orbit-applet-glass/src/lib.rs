// SPDX-License-Identifier: GPL-3.0-only

mod app;
mod apps;
pub mod config;
mod localize;
pub mod theme_alpha;

pub fn run() -> cosmic::iced::Result {
    localize::localize();

    cosmic::applet::run::<app::Glass>(())
}
