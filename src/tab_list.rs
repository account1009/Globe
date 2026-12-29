// SPDX-License-Identifier: GPL-3.0-or-later
//! The button with the open tabs of all windows, those that were closed recently, and a search in both.
use crate::{app, closed, engine, library, menu, start_page, store, tab::Tab, window::Window, shortcuts};
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::{cell::RefCell, rc::Rc};

/// How many closed tabs are listed, unless another number was chosen.
pub const CLOSED: i64 = 25;

struct List {
    search: gtk::SearchEntry,
    scroll: gtk::ScrolledWindow,
    /// Each with its heading.
    open: (gtk::Box, gtk::ListBox),
    closed: (gtk::Box, gtk::ListBox),
    nothing: gtk::Label,
    popover: gtk::Popover,
    /// What a click on each row does.
    actions: RefCell<Vec<(gtk::ListBoxRow, Rc<dyn Fn()>)>>,
    /// The closed windows whose tabs are listed, with their rows.
    unfolded: RefCell<Vec<u64>>,
    windows: RefCell<Vec<gtk::ListBoxRow>>,
}

#[derive(Clone)]
pub struct TabList {
    pub button: gtk::MenuButton,
    list: Rc<List>,
}

impl TabList {
    pub fn new() -> Self {
        let section = |title: &str| {
            let heading = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            heading.append(&gtk::Label::builder().label(title).xalign(0.0).hexpand(true).css_classes(["heading"]).build());
            (heading, gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build())
        };
        let (open, closed) = (section("Open Tabs"), section("Recently Closed"));
        let clear = gtk::Button::builder().label("Clear").tooltip_text("Forget the Closed Tabs").valign(gtk::Align::Center).css_classes(["flat", "clear"]).build();
        closed.0.append(&clear);
        let nothing = gtk::Label::builder().label("No Results").css_classes(["dim-label"]).margin_top(12).margin_bottom(18).build();
        let sections = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for (heading, list) in [&open, &closed] {
            sections.append(heading);
            sections.append(list);
        }
        sections.append(&nothing);
        let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(560).child(&sections).build();
        let search = gtk::SearchEntry::builder().placeholder_text("Search Tabs").build();
        shortcuts::keep_from(&search);
        let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).width_request(340).build();
        content.append(&search);
        content.append(&scroll);
        let popover = gtk::Popover::builder().child(&content).has_arrow(false).halign(gtk::Align::Start).css_classes(["tab-list"]).build();
        let button = gtk::MenuButton::builder().icon_name("pan-down-symbolic").tooltip_text("Search Tabs").popover(&popover).build();
        let list = Rc::new(List { search, scroll, open, closed, nothing, popover, actions: Default::default(), unfolded: Default::default(), windows: Default::default() });
        let weak = Rc::downgrade(&list);
        clear.connect_clicked(move |_| if let Some(list) = weak.upgrade() {
            // The button would take the focus with it, and that closes the popover.
            list.search.grab_focus();
            closed::forget_all();
        });
        for rows in [&list.open.1, &list.closed.1] {
            let weak = Rc::downgrade(&list);
            rows.connect_row_activated(move |_, row| if let Some(list) = weak.upgrade() {
                let action = list.actions.borrow().iter().find(|(other, _)| other == row).map(|(_, action)| action.clone());
                // A closed window only shows its tabs.
                if !list.windows.borrow().contains(row) {
                    list.popover.popdown();
                }
                if let Some(action) = action {
                    action();
                }
            });
        }

        let filled = |list: &Rc<List>| { let weak = Rc::downgrade(list); move || if let Some(list) = weak.upgrade() { list.fill() } };
        list.popover.connect_show({ let (fill, weak) = (filled(&list), Rc::downgrade(&list)); move |_| {
            if let Some(list) = weak.upgrade() {
                list.search.set_text("");
                list.unfolded.take();
                list.scroll.vadjustment().set_value(0.0);
                list.search.grab_focus();
            }
            fill();
        } });
        // GTK gives the focus to the button now, and what is typed next would not get to the page.
        list.popover.connect_closed(glib::clone!(#[weak] button, move |_| {
            glib::idle_add_local_once(move || if let Some(window) = Window::of(&button)
                && gtk::prelude::GtkWindowExt::focus(&window.window).is_none_or(|focus| focus == button || focus.is_ancestor(&button))
                && let Some(tab) = window.current() {
                tab.focus();
            });
        }));
        list.search.connect_search_changed({ let fill = filled(&list); move |_| fill() });
        // The entry keeps Escape from the popover.
        list.search.connect_stop_search(glib::clone!(#[weak(rename_to = popover)] list.popover, move |_| popover.popdown()));
        // Enter goes to the first one.
        let weak = Rc::downgrade(&list);
        list.search.connect_activate(move |_| if let Some(list) = weak.upgrade() {
            list.fill();
            if let Some(row) = list.open.1.row_at_index(0).or_else(|| list.closed.1.row_at_index(0)) {
                row.emit_activate();
            }
        });
        Self { button, list }
    }

    /// Called when a tab has closed, or a closed one is no longer kept.
    pub fn closed_changed(&self) {
        if self.list.popover.is_visible() {
            self.list.fill_closed();
        }
    }
}

impl List {
    fn matches(&self, title: &str, url: &str) -> bool {
        let page = format!("{title} {url}").to_lowercase();
        self.search.text().to_lowercase().split_whitespace().all(|word| page.contains(word))
    }

    fn empty(&self, list: &gtk::ListBox) {
        self.actions.borrow_mut().retain(|(row, _)| row.parent().is_some_and(|parent| &parent != list));
        list.remove_all();
    }

    fn fill(self: &Rc<Self>) {
        let Some(window) = Window::of(&self.popover) else { return };
        let (heading, list) = &self.open;
        self.empty(list);
        for tab in app::recent_tabs(window.private).into_iter().filter(|tab| self.matches(&tab.display_title(), &tab.url.borrow())) {
            self.add_open(&tab);
        }
        heading.set_visible(list.first_child().is_some());
        self.fill_closed();
    }

    fn add_open(self: &Rc<Self>, tab: &Tab) {
        let row = row(&tab.display_title(), &tab.url.borrow(), tab.icon.borrow().as_ref(), tab.last_shown.get());
        let close = gtk::Button::builder().icon_name("window-close-symbolic").tooltip_text("Close Tab").valign(gtk::Align::Center).css_classes(["flat", "circular"]).build();
        row.child().and_downcast::<gtk::Box>().expect("the row has a box").append(&close);
        // The list must not keep a tab alive.
        let weak = Rc::downgrade(&tab.0);
        self.actions.borrow_mut().push((row.clone(), Rc::new({ let weak = weak.clone(); move || {
            if let Some(tab) = weak.upgrade().map(Tab) {
                app::show_tab(&tab);
                if let Some(window) = Window::of(&tab.root) {
                    window.present();
                }
                tab.focus();
            }
        } })));
        let list = Rc::downgrade(self);
        close.connect_clicked(glib::clone!(#[weak] row, move |_| {
            let (Some(list), Some(tab)) = (list.upgrade(), weak.upgrade().map(Tab)) else { return };
            // The row would take the focus with it, and that closes the popover.
            list.search.grab_focus();
            list.open.1.remove(&row);
            list.open.0.set_visible(list.open.1.first_child().is_some());
            if let Some(window) = Window::of(&tab.root) {
                window.close_tab(&tab);
            }
        }));
        self.open.1.append(&row);
    }

    /// The menu of a closed tab.
    fn closed_menu(&self, row: &gtk::ListBoxRow, id: u64, page: &store::Page) -> gtk::MenuButton {
        let (popover, search, row_, page) = (self.popover.downgrade(), self.search.downgrade(), row.downgrade(), page.clone());
        menu::button(row, move || {
            let Some(row) = row_.upgrade() else { return Vec::new() };
            // Opening it takes it from the list, as a click on it does.
            let open = start_page::ways_to_open(row.upcast_ref(), &page.url).into_iter().map(|(label, run)| {
                let popover = popover.clone();
                (label, Box::new(move || {
                    run();
                    closed::forget_one(id);
                    if let Some(popover) = popover.upgrade() {
                        popover.popdown();
                    }
                }) as Box<dyn Fn()>)
            }).collect();
            let keep_open = { let search = search.clone(); move || if let Some(search) = search.upgrade() { search.grab_focus(); } };
            let (copied, from) = (page.url.clone(), row.downgrade());
            let mut keep: Vec<menu::Item> = Vec::new();
            if !store::is_bookmarked(&page.url) {
                let page = page.clone();
                keep.push(("Add to _Bookmarks", Box::new(move || {
                    library::add_bookmark(&page.url, &page.title);
                })));
            }
            keep.push(("_Copy Address", Box::new(move || if let Some(row) = from.upgrade() { menu::copy(&row, &copied) })));
            let (url, keep_open_too) = (page.url.clone(), keep_open.clone());
            vec![open, keep, vec![
                ("_Remove From List", Box::new(move || {
                    keep_open();
                    closed::forget_one(id);
                })),
                ("_Delete From History", Box::new(move || {
                    keep_open_too();
                    app::forget_page(&url);
                })),
            ]]
        })
    }

    fn fill_closed(self: &Rc<Self>) {
        let Some(window) = Window::of(&self.popover) else { return };
        let (heading, list) = &self.closed;
        self.empty(list);
        self.windows.take();
        // An incognito window does not show what others had open.
        let entries = if window.private { Vec::new() } else { closed::entries() };
        let most = store::number("closed-tabs", CLOSED).max(1) as usize;
        if self.search.text().trim().is_empty() {
            for entry in entries.iter().rev().take(most) {
                match &entry.tabs[..] {
                    [tab] => list.append(&self.closed_tab(tab, entry.time)),
                    _ => self.add_window(entry),
                }
            }
        } else {
            // The windows do not matter for what is looked for.
            let tabs = entries.iter().rev().flat_map(|entry| entry.tabs.iter().map(|tab| (tab, entry.time)));
            for (tab, time) in tabs.filter(|(tab, _)| self.matches(&tab.page.title, &tab.page.url)).take(most) {
                list.append(&self.closed_tab(tab, time));
            }
        }
        heading.set_visible(list.first_child().is_some());
        self.nothing.set_visible(!heading.is_visible() && !self.open.0.is_visible());
    }

    /// Opens a closed tab, or a window with all of its tabs.
    fn reopens(&self, row: &gtk::ListBoxRow, id: u64) {
        let popover = self.popover.downgrade();
        self.actions.borrow_mut().push((row.clone(), Rc::new(move || if let Some(window) = popover.upgrade().and_then(|popover| Window::of(&popover)) {
            closed::reopen(&window, Some(id));
        })));
    }
    fn closed_tab(&self, tab: &closed::Tab, time: i64) -> gtk::ListBoxRow {
        let title = if tab.page.title.is_empty() { engine::url_for_display(&tab.page.url) } else { tab.page.title.clone() };
        let row = row(&title, &tab.page.url, tab.icon().as_ref(), time);
        content(&row).append(&self.closed_menu(&row, tab.id, &tab.page));
        self.reopens(&row, tab.id);
        row
    }

    /// A closed window. Its tabs are below it after a click.
    fn add_window(self: &Rc<Self>, entry: &closed::Entry) {
        let mut sites: Vec<String> = Vec::new();
        for name in entry.tabs.iter().map(|tab| site(&tab.page.url)) {
            if !sites.contains(&name) {
                sites.push(name);
            }
        }
        let ago = ago(glib::real_time() / 1_000_000 - entry.time);
        let head = plain_row(&gio::ThemedIcon::new("focus-windows-symbolic").upcast(), &format!("{} tabs", entry.tabs.len()), &format!("{ago} • {}", sites.join(", ")));
        let arrow = gtk::Image::from_icon_name("pan-end-symbolic");
        let (id, search, popover) = (entry.id, self.search.downgrade(), self.popover.downgrade());
        content(&head).append(&menu::button(&head, move || {
            let (search, popover) = (search.clone(), popover.clone());
            vec![vec![
                ("_Restore Window", Box::new(move || if let Some(popover) = popover.upgrade() && let Some(window) = Window::of(&popover) {
                    popover.popdown();
                    closed::reopen(&window, Some(id));
                }) as Box<dyn Fn()>),
                ("Remove _From List", Box::new(move || {
                    if let Some(search) = search.upgrade() {
                        search.grab_focus();
                    }
                    closed::forget_one(id);
                })),
            ]]
        }));
        content(&head).append(&arrow);
        self.closed.1.append(&head);
        self.windows.borrow_mut().push(head.clone());

        let below: Rc<RefCell<Vec<gtk::ListBoxRow>>> = Default::default();
        let (list, entry) = (Rc::downgrade(self), entry.clone());
        let fold: Rc<dyn Fn()> = Rc::new(glib::clone!(#[weak] head, #[weak] arrow, move || {
            let Some(list) = list.upgrade() else { return };
            let rows = below.take();
            if !rows.is_empty() {
                arrow.set_icon_name(Some("pan-end-symbolic"));
                list.unfolded.borrow_mut().retain(|other| *other != entry.id);
                list.actions.borrow_mut().retain(|(row, _)| !rows.contains(row));
                rows.iter().for_each(|row| list.closed.1.remove(row));
                return;
            }
            arrow.set_icon_name(Some("pan-down-symbolic"));
            if !list.unfolded.borrow().contains(&entry.id) {
                list.unfolded.borrow_mut().push(entry.id);
            }
            let whole = plain_row(&gio::ThemedIcon::new("window-new-symbolic").upcast(), "Restore Window", "");
            list.reopens(&whole, entry.id);
            let mut rows = vec![whole];
            rows.extend(entry.tabs.iter().map(|tab| list.closed_tab(tab, entry.time)));
            for (place, row) in (head.index() + 1..).zip(&rows) {
                row.add_css_class("inside");
                list.closed.1.insert(row, place);
            }
            below.replace(rows);
        }));
        self.actions.borrow_mut().push((head, fold.clone()));
        if self.unfolded.borrow().contains(&id) {
            fold();
        }
    }
}

fn content(row: &gtk::ListBoxRow) -> gtk::Box {
    row.child().and_downcast().expect("the row has a box")
}

fn row(title: &str, url: &str, icon: Option<&gdk::Texture>, time: i64) -> gtk::ListBoxRow {
    let icon = icon.map_or_else(|| gio::ThemedIcon::new("globe-website-symbolic").upcast::<gio::Icon>(), |icon| icon.clone().upcast());
    let (site, ago) = (site(url), ago(glib::real_time() / 1_000_000 - time));
    plain_row(&icon, title, &if site.is_empty() { ago } else { format!("{site} • {ago}") })
}
fn plain_row(icon: &gio::Icon, title: &str, more: &str) -> gtk::ListBoxRow {
    let label = |text: &str, classes: &[&str]| gtk::Label::builder().label(text).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(classes.to_vec()).build();
    let texts = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).valign(gtk::Align::Center).build();
    texts.append(&label(title, &[]));
    if !more.is_empty() {
        texts.append(&label(more, &["caption", "dim-label"]));
    }
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    content.append(&gtk::Image::builder().gicon(icon).pixel_size(16).build());
    content.append(&texts);
    gtk::ListBoxRow::builder().child(&content).build()
}

/// The host, or for a file and the like all of the address.
pub fn site(url: &str) -> String {
    let host = glib::Uri::parse(url, glib::UriFlags::PARSE_RELAXED).ok().and_then(|uri| uri.host()).filter(|host| !host.is_empty());
    host.map_or_else(|| engine::url_for_display(url), |host| host.trim_start_matches("www.").to_owned())
}

fn ago(seconds: i64) -> String {
    match seconds / 60 {
        ..1 => "just now".into(),
        minutes @ 1..60 => format!("{minutes} min ago"),
        minutes @ 60..1440 => format!("{} h ago", minutes / 60),
        minutes => format!("{} d ago", minutes / 1440),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn times() {
        for (seconds, text) in [(-5, "just now"), (59, "just now"), (60, "1 min ago"), (3599, "59 min ago"), (3600, "1 h ago"), (86400, "1 d ago")] {
            assert_eq!(super::ago(seconds), text);
        }
    }
}
