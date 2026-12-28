// SPDX-License-Identifier: GPL-3.0-or-later
//! What the button at the start of the address opens in the layout of Chrome: the website, and what can be done with its page.
use crate::{engine, shortcuts, store, tab::Tab};
use gtk::{glib, pango, prelude::*};

/// A line that does something.
struct Row {
    button: gtk::Button,
    icon: gtk::Image,
    label: gtk::Label,
    keys: gtk::Label,
    action: &'static str,
}

pub struct SitePanel {
    pub popover: gtk::Popover,
    site: gtk::Label,
    zoom: gtk::Button,
    security: Row,
    find: Row,
    bookmark: Row,
    mute: Row,
}

fn label(classes: &[&str]) -> gtk::Label {
    gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(pango::EllipsizeMode::End).css_classes(classes.to_vec()).build()
}

impl Row {
    fn new(popover: &gtk::Popover, icon: &str, text: &str, action: &'static str, end: Option<&str>) -> Self {
        let line = gtk::Box::builder().spacing(12).build();
        let (icon, label, keys) = (gtk::Image::from_icon_name(icon), label(&[]), gtk::Label::builder().css_classes(["dim-label"]).build());
        label.set_label(text);
        line.append(&icon);
        line.append(&label);
        line.append(&keys);
        if let Some(end) = end {
            line.append(&gtk::Image::from_icon_name(end));
        }
        let button = gtk::Button::builder().child(&line).css_classes(["flat", "row"]).build();
        button.connect_clicked(glib::clone!(#[weak] popover, move |button| {
            popover.popdown();
            let _ = button.activate_action(action, None);
        }));
        Self { button, icon, label, keys, action }
    }

    fn show_keys(&self) {
        let keys = shortcuts::keys_of(self.action).first().and_then(|keys| gtk::accelerator_parse(keys));
        self.keys.set_label(&keys.map(|(key, modifiers)| gtk::accelerator_get_label(key, modifiers).to_string()).unwrap_or_default());
    }
}

impl SitePanel {
    pub fn new() -> Self {
        let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).width_request(320).build();
        let popover = gtk::Popover::builder().child(&content).has_arrow(false).halign(gtk::Align::Start).css_classes(["site-panel"]).build();

        let site = label(&["site-name"]);
        let close = gtk::Button::builder().icon_name("window-close-symbolic").tooltip_text("Close").css_classes(["flat", "circular"]).build();
        close.connect_clicked(glib::clone!(#[weak] popover, move |_| popover.popdown()));
        let top = gtk::Box::builder().css_classes(["top"]).build();
        top.append(&site);
        top.append(&close);

        let row = |icon, text, action, end| Row::new(&popover, icon, text, action, end);
        let security = row("channel-secure-symbolic", "", "win.security", Some("go-next-symbolic"));
        let find = row("edit-find-symbolic", "Find in Page…", "win.find", None);
        let bookmark = row("non-starred-symbolic", "", "win.bookmark", None);
        let mute = row("audio-volume-muted-symbolic", "", "win.mute", None);
        let settings = row("emblem-system-symbolic", "Site Settings", "win.site-settings", Some("adw-external-link-symbolic"));

        let part = |tooltip: &str, action: &str| gtk::Button::builder().tooltip_text(tooltip).action_name(action).valign(gtk::Align::Center).css_classes(["flat"]).build();
        let (less, zoom, more) = (part("Zoom Out", "win.zoom-out"), part("Reset Zoom", "win.zoom-reset"), part("Zoom In", "win.zoom-in"));
        less.set_icon_name("list-remove-symbolic");
        more.set_icon_name("list-add-symbolic");
        for round in [&less, &more] {
            round.add_css_class("circular");
        }
        zoom.set_label("100%");
        zoom.add_css_class("numeric");
        let zooming = gtk::Box::builder().spacing(12).css_classes(["row"]).build();
        let text = label(&[]);
        text.set_label("Zoom");
        zooming.append(&gtk::Image::from_icon_name("zoom-fit-best-symbolic"));
        zooming.append(&text);
        let parts = gtk::Box::builder().spacing(3).build();
        [&less, &zoom, &more].into_iter().for_each(|part| parts.append(part));
        zooming.append(&parts);

        content.append(&top);
        content.append(&security.button);
        content.append(&zooming);
        content.append(&find.button);
        content.append(&bookmark.button);
        content.append(&mute.button);
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        content.append(&settings.button);
        Self { popover, site, zoom, security, find, bookmark, mute }
    }

    pub fn show(&self, tab: &Tab, site: &str) {
        let url = tab.url.borrow();
        self.site.set_label(site);
        self.zoom.set_label(&format!("{:.0}%", tab.zoom.get() * 100.0));
        let host = glib::Uri::parse(&url, glib::UriFlags::PARSE_RELAXED).ok().and_then(|uri| uri.host());
        // Not more than the address tells, see dialogs::security.
        let (icon, text) = if host.is_some_and(|host| crate::location::is_local(&host)) {
            ("computer-symbolic", "On This Computer")
        } else if url.starts_with("https:") {
            ("channel-secure-symbolic", "Connection Is Encrypted")
        } else if url.starts_with("http:") {
            ("channel-insecure-symbolic", "Connection Is Not Secure")
        } else {
            ("computer-symbolic", "Local Page")
        };
        self.security.icon.set_icon_name(Some(icon));
        self.security.label.set_label(text);
        let marked = store::is_bookmarked(&url);
        self.bookmark.icon.set_icon_name(Some(if marked { "starred-symbolic" } else { "non-starred-symbolic" }));
        self.bookmark.label.set_label(if marked { "Edit Bookmark…" } else { "Add Bookmark…" });
        let muted = tab.has(engine::MUTED);
        self.mute.button.set_visible(muted || tab.has(engine::PLAYS_AUDIO));
        self.mute.icon.set_icon_name(Some(if muted { "audio-volume-high-symbolic" } else { "audio-volume-muted-symbolic" }));
        self.mute.label.set_label(if muted { "Unmute Tab" } else { "Mute Tab" });
        [&self.find, &self.bookmark, &self.mute].into_iter().for_each(Row::show_keys);
    }
}
