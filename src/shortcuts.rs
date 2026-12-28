// SPDX-License-Identifier: GPL-3.0-or-later
//! Keyboard shortcuts. A page gets most keys first, and the browser those that the page made no use of.
use gtk::{gdk, gio, prelude::*};

/// The keys, the action they stand for, and whether they are the browser's even while a page has the focus.
pub const SHORTCUTS: &[(&str, &str, bool)] = &[
    ("<Control>t", "win.new-tab", true),
    ("<Control>w", "win.close-tab", true),
    ("<Control>n", "app.new-window", true),
    ("<Control><Shift>n", "app.new-private-window", true),
    ("<Control><Shift>p", "app.new-private-window", true),
    ("<Control>q", "app.quit", true),
    ("<Control><Shift>t", "win.reopen-tab", true),
    ("<Control>Page_Up", "win.previous-tab", true),
    ("<Control>Page_Down", "win.next-tab", true),
    ("<Control><Shift>Tab", "win.previous-tab", true),
    ("<Control><Shift>ISO_Left_Tab", "win.previous-tab", true),
    ("<Control>Tab", "win.next-tab", true),
    ("<Control><Shift>o", "win.overview", true),
    ("<Control><Shift>a", "win.search-tabs", true),
    ("<Control>l", "win.focus-location", true),
    ("<Alt>d", "win.focus-location", true),
    ("F6", "win.focus-location", true),
    ("<Alt>Left", "win.back", false),
    ("<Alt>Right", "win.forward", false),
    ("<Alt>Home", "win.home", false),
    ("<Control>r", "win.reload", false),
    ("F5", "win.reload", false),
    ("<Control><Shift>r", "win.reload-bypass-cache", false),
    ("<Control>f", "win.find", false),
    ("<Control>g", "win.find-next", false),
    ("<Control><Shift>g", "win.find-previous", false),
    ("<Control>plus", "win.zoom-in", false),
    ("<Control>equal", "win.zoom-in", false),
    ("<Control>KP_Add", "win.zoom-in", false),
    ("<Control>minus", "win.zoom-out", false),
    ("<Control>KP_Subtract", "win.zoom-out", false),
    ("<Control>0", "win.zoom-reset", false),
    ("<Control>d", "win.bookmark", false),
    ("<Control><Alt>b", "win.bookmarks", false),
    ("<Control>h", "win.history", false),
    ("<Control>j", "win.downloads", false),
    ("<Control><Shift>y", "win.downloads", false),
    ("<Control>u", "win.view-source", false),
    ("<Control>m", "win.mute", false),
    ("F11", "win.fullscreen", false),
    ("<Control>comma", "app.preferences", false),
    ("<Control>question", "app.shortcuts", false),
    ("F10", "win.menu", false),
    ("Escape", "win.stop", false),
];

/// A menu item that shows its shortcut.
pub fn menu_item(label: &str, action: &str) -> gio::MenuItem {
    let item = gio::MenuItem::new(Some(label), Some(action));
    if let Some(shortcut) = SHORTCUTS.iter().find(|shortcut| shortcut.1 == action) {
        item.set_attribute_value("accel", Some(&shortcut.0.to_variant()));
    }
    item
}

fn find(key: gdk::Key, state: gdk::ModifierType) -> Option<&'static (&'static str, &'static str, bool)> {
    let mask = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::SUPER_MASK;
    let state = state & mask;
    let lower = key.to_lower();
    SHORTCUTS.iter().find(|(accelerator, ..)| {
        let Some((wanted, modifiers)) = gtk::accelerator_parse(*accelerator) else { return false };
        // The shift that it takes to type a symbol, such as a plus, is not part of the shortcut.
        let typed_with_shift = !wanted.is_upper_or_lower_letter() && state == modifiers | gdk::ModifierType::SHIFT_MASK && wanted.to_unicode().is_some();
        wanted == lower && (state == modifiers || typed_with_shift)
    })
}

trait Letter {
    fn is_upper_or_lower_letter(&self) -> bool;
}
impl Letter for gdk::Key {
    fn is_upper_or_lower_letter(&self) -> bool {
        self.to_unicode().is_some_and(char::is_alphabetic)
    }
}

pub fn is_reserved(key: gdk::Key, state: gdk::ModifierType) -> bool {
    find(key, state).is_some_and(|shortcut| shortcut.2)
}

pub fn action(key: gdk::Key, state: gdk::ModifierType) -> Option<&'static str> {
    find(key, state).map(|shortcut| shortcut.1)
}

/// Text fields of GTK change their direction with Ctrl+Shift+T, which has to reopen a tab instead.
pub fn keep_from(entry: &impl IsA<gtk::Editable>) {
    if let Some(text) = entry.delegate() {
        text.upcast_ref::<gtk::Widget>().action_set_enabled("misc.toggle-direction", false);
    }
}

/// Handles the shortcuts wherever in the window the focus is, once the focused widget made no use of the key.
pub fn add_to(window: &impl IsA<gtk::Widget>) {
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(|controller, key, _, state| match action(key, state) {
        Some(name) if controller.widget().is_some_and(|widget| widget.activate_action(name, None).is_ok()) => gtk::glib::Propagation::Stop,
        _ => gtk::glib::Propagation::Proceed,
    });
    window.add_controller(keys);
    // A text entry would take this one, to select nothing.
    let first = gtk::EventControllerKey::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
    first.connect_key_pressed(|controller, key, _, state| match action(key, state) {
        Some(name @ "win.search-tabs") if controller.widget().is_some_and(|widget| widget.activate_action(name, None).is_ok()) => gtk::glib::Propagation::Stop,
        _ => gtk::glib::Propagation::Proceed,
    });
    window.add_controller(first);
}

pub fn show(window: &impl IsA<gtk::Widget>) {
    use adw::prelude::*;
    let dialog = adw::ShortcutsDialog::new();
    let sections: [(&str, &[(&str, &str)]); 4] = [
        ("Tabs and Windows", &[("New Tab", "win.new-tab"), ("Close Tab", "win.close-tab"), ("Reopen Closed Tab", "win.reopen-tab"), ("Next Tab", "win.next-tab"),
            ("Previous Tab", "win.previous-tab"), ("View Open Tabs", "win.overview"), ("Search Tabs", "win.search-tabs"), ("New Window", "app.new-window"), ("New Incognito Window", "app.new-private-window"), ("Quit", "app.quit")]),
        ("Navigation", &[("Go to Address Bar", "win.focus-location"), ("Back", "win.back"), ("Forward", "win.forward"), ("Reload", "win.reload"),
            ("Reload Without Cache", "win.reload-bypass-cache"), ("Stop", "win.stop")]),
        ("Pages", &[("Find in Page", "win.find"), ("Next Match", "win.find-next"), ("Previous Match", "win.find-previous"), ("Zoom In", "win.zoom-in"), ("Zoom Out", "win.zoom-out"),
            ("Reset Zoom", "win.zoom-reset"), ("Bookmark Page", "win.bookmark"), ("Mute Tab", "win.mute"), ("View Source", "win.view-source"), ("Fullscreen", "win.fullscreen")]),
        ("General", &[("Bookmarks", "win.bookmarks"), ("History", "win.history"), ("Downloads", "win.downloads"), ("Main Menu", "win.menu"), ("Preferences", "app.preferences"), ("Keyboard Shortcuts", "app.shortcuts")]),
    ];
    for (title, items) in sections {
        let section = adw::ShortcutsSection::new(Some(title));
        for (title, action) in items {
            if let Some(shortcut) = SHORTCUTS.iter().find(|shortcut| shortcut.1 == *action) {
                section.add(adw::ShortcutsItem::new(title, shortcut.0));
            }
        }
        dialog.add(section);
    }
    dialog.present(Some(window));
}
