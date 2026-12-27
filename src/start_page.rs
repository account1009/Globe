// SPDX-License-Identifier: GPL-3.0-or-later
//! What a new tab shows: the sites that are visited most.
use crate::{store, window};
use adw::prelude::*;
use gtk::{gdk, glib};

pub fn new(private: bool) -> gtk::Widget {
    if private {
        return adw::StatusPage::builder().icon_name("user-not-tracked-symbolic").title("Incognito Mode")
            .description("Pages from this window are not kept in the history, and its cookies are forgotten once all incognito windows are closed. Downloaded files and bookmarks are kept.")
            .build().upcast();
    }
    let sites = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).homogeneous(true).halign(gtk::Align::Center)
        .min_children_per_line(2).max_children_per_line(4).column_spacing(12).row_spacing(12).build();
    let heading = gtk::Label::builder().label("Most Visited").halign(gtk::Align::Start).css_classes(["title-2"]).build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 24);
    content.set_margin_top(48);
    content.set_margin_bottom(48);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.append(&heading);
    content.append(&sites);
    let clamp = adw::Clamp::builder().maximum_size(820).child(&content).build();
    let empty = adw::StatusPage::builder().icon_name(crate::APP_ID).title("Welcome to GoBird")
        .description("Type an address or a search above to begin. The sites you visit most will appear here.").build();
    let stack = gtk::Stack::new();
    stack.add_named(&empty, Some("empty"));
    stack.add_named(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&clamp).build(), Some("sites"));

    stack.connect_map(glib::clone!(#[weak] sites, move |stack| {
        sites.remove_all();
        let pages = store::most_visited(12);
        stack.set_visible_child_name(if pages.is_empty() { "empty" } else { "sites" });
        for page in pages {
            sites.append(&tile(&page));
        }
    }));
    stack.upcast()
}

fn tile(page: &store::Page) -> gtk::Button {
    let host = store::host(&page.url);
    let title = if page.title.is_empty() { &host } else { &page.title };
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let icon = store::icon(&host).and_then(|png| gdk::Texture::from_bytes(&glib::Bytes::from_owned(png)).ok());
    let image = icon.map_or_else(|| gtk::Image::from_icon_name("gobird-website-symbolic"), |icon| gtk::Image::from_paintable(Some(&icon)));
    image.set_pixel_size(32);
    image.set_halign(gtk::Align::Center);
    image.add_css_class("site-icon");
    content.append(&image);
    let label = |text: &str, classes: &[&str]| gtk::Label::builder().label(text).ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(16).max_width_chars(16).css_classes(classes.to_vec()).build();
    content.append(&label(title, &["heading"]));
    content.append(&label(&host, &["caption", "dim-label"]));
    let button = gtk::Button::builder().child(&content).tooltip_text(&page.url).css_classes(["card", "site"]).build();
    let url = page.url.clone();
    button.connect_clicked(move |button| {
        if let Some(tab) = window::Window::of(button).and_then(|window| window.current()) {
            tab.load(&url);
        }
    });
    button
}
