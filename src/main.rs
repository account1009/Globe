// SPDX-License-Identifier: GPL-3.0-or-later
//! GoBird: a GNOME web browser on the Ladybird engine.
mod app;
mod dialogs;
mod downloads;
mod engine;
mod ffi;
mod library;
mod location;
mod page_view;
mod preferences;
mod relay;
mod shortcuts;
mod start_page;
mod store;
mod tab;
mod tab_card;
mod tab_list;
mod tiny_tabs;
mod window;

pub const APP_ID: &str = "io.github.fastrizwaan.GoBird";

fn main() -> gtk::glib::ExitCode {
    app::run()
}
