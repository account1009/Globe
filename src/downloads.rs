// SPDX-License-Identifier: GPL-3.0-or-later
//! The list of downloads since the start, which all windows show behind a button. Those that are over are also kept in
//! the store, as the engine only remembers the others.
use crate::{app, engine::Event, ffi, store};
use adw::prelude::*;
use gtk::{gio, glib};
use std::{cell::RefCell, collections::HashMap, path::{Path, PathBuf}};

const IN_PROGRESS: i64 = 0;
const PAUSED: i64 = 1;
pub const COMPLETED: i64 = 2;
pub const CANCELED: i64 = 3;

struct Download {
    id: u64,
    status: i64,
    received: i64,
    total: i64,
    path: PathBuf,
    error: Option<String>,
}

/// The widgets of one list. It belongs to a window's button, or to a dialog that only wants the downloads under way.
struct View {
    owner: glib::WeakRef<gtk::Widget>,
    only_active: bool,
    list: gtk::ListBox,
    rows: Vec<(u64, Row)>,
}
#[derive(Clone)]
struct Row {
    row: gtk::ListBoxRow,
    name: gtk::Label,
    status: gtk::Label,
    progress: gtk::ProgressBar,
    pause: gtk::Button,
    stop: gtk::Button,
}

thread_local! {
    static DOWNLOADS: RefCell<Vec<Download>> = const { RefCell::new(Vec::new()) };
    static VIEWS: RefCell<Vec<View>> = const { RefCell::new(Vec::new()) };
    /// Where the store has the downloads of this run that are over.
    static STORED: RefCell<HashMap<u64, i64>> = RefCell::default();
    /// Called after the store got another download, for as long as they return true.
    static WATCHERS: RefCell<Vec<Box<dyn Fn() -> bool>>> = const { RefCell::new(Vec::new()) };
}

/// The downloads under way, for as long as the owner exists.
pub fn active_list(owner: &impl IsA<gtk::Widget>) -> gtk::ListBox {
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    add_view(owner, &list, true);
    list
}

pub fn watch(watcher: impl Fn() -> bool + 'static) {
    WATCHERS.with_borrow_mut(|all| all.push(Box::new(watcher)));
}

fn add_view(owner: &impl IsA<gtk::Widget>, list: &gtk::ListBox, only_active: bool) {
    let view = View { owner: owner.upcast_ref::<gtk::Widget>().downgrade(), only_active, list: list.clone(), rows: Vec::new() };
    VIEWS.with_borrow_mut(|views| views.push(view));
    refresh();
}

pub fn button() -> gtk::MenuButton {
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["downloads"]).build();
    list.set_placeholder(Some(&gtk::Label::builder().label("No downloads").css_classes(["dim-label"]).margin_top(24).margin_bottom(24).build()));
    list.connect_row_activated(|_, row| {
        let id = VIEWS.with_borrow(|views| views.iter().flat_map(|view| &view.rows).find(|(_, other)| &other.row == row).map(|(id, _)| *id));
        if let Some(path) = id.and_then(|id| DOWNLOADS.with_borrow(|all| all.iter().find(|d| d.id == id && d.status == COMPLETED).map(|d| d.path.clone()))) {
            open(&path, row, false);
        }
    });
    let scroller = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(420).width_request(300).child(&list).build();
    let all = gtk::Button::builder().label("Show All Downloads").css_classes(["flat"]).build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&scroller);
    content.append(&all);
    let popover = gtk::Popover::builder().child(&content).build();
    all.connect_clicked(glib::clone!(#[weak] popover, move |all| {
        popover.popdown();
        let _ = all.activate_action("win.downloads", None);
    }));
    let button = gtk::MenuButton::builder().icon_name("folder-download-symbolic").tooltip_text("Downloads").popover(&popover).visible(false).build();
    add_view(&button, &list, false);
    button
}

fn is_extension(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("xpi"))
}

/// Opens a file, or the folder that it is in.
pub fn open(path: &Path, widget: &impl IsA<gtk::Widget>, folder: bool) {
    if !folder && is_extension(path) {
        if let Some(popover) = widget.ancestor(gtk::Popover::static_type()).and_downcast::<gtk::Popover>() {
            popover.popdown();
        }
        return crate::extensions::install(path);
    }
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(path)));
    let window = widget.root().and_downcast::<gtk::Window>();
    let widget = widget.clone().upcast::<gtk::Widget>();
    let done = move |result: Result<(), glib::Error>| if let Err(error) = result && !error.matches(gtk::DialogError::Dismissed) {
        app::toast(&widget, "The file could not be opened");
    };
    if folder {
        launcher.open_containing_folder(window.as_ref(), gio::Cancellable::NONE, done);
    } else {
        launcher.launch(window.as_ref(), gio::Cancellable::NONE, done);
    }
}

pub fn update(event: Event) {
    let download = Download { id: event.id, status: event.a, received: event.b, total: event.c, path: event.s2.unwrap_or_default().into(), error: event.s3 };
    let name = file_name(&download.path);
    let (path, size) = (download.path.clone(), if download.status == COMPLETED { download.received } else { download.total.max(0) });
    let (status, before) = (download.status, DOWNLOADS.with_borrow_mut(|all| match all.iter_mut().find(|other| other.id == download.id) {
        Some(other) => Some(std::mem::replace(other, download).status),
        None => {
            all.insert(0, download);
            None
        }
    }));
    // Nothing is kept of the downloads of incognito windows but the files.
    if status >= COMPLETED && before != Some(status) && event.d == 0 {
        let earlier = STORED.with_borrow(|stored| stored.get(&event.id).copied());
        if let Some(id) = store::add_download(earlier, event.s1.as_deref().unwrap_or_default(), &path, size, status) {
            STORED.with_borrow_mut(|stored| stored.insert(event.id, id));
        }
        WATCHERS.with_borrow_mut(|all| all.retain(|watcher| watcher()));
    }
    refresh();
    let Some(window) = app::active_window() else { return };
    if before.is_none() && status == IN_PROGRESS {
        app::toast(&window.window, &format!("Downloading {name}"));
    } else if before == Some(IN_PROGRESS) && status == COMPLETED && is_extension(&path) {
        let toast = adw::Toast::builder().title(format!("Downloaded {name}")).use_markup(false).button_label("Install").priority(adw::ToastPriority::High).timeout(20).build();
        toast.connect_button_clicked(move |_| crate::extensions::install(&path));
        window.toasts.add_toast(toast);
    } else if before == Some(IN_PROGRESS) && status == COMPLETED {
        app::toast(&window.window, &format!("Downloaded {name}"));
    }
}

pub fn remove(id: u64) {
    DOWNLOADS.with_borrow_mut(|all| all.retain(|download| download.id != id));
    refresh();
}

pub fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "Download".into())
}

fn new_row(id: u64) -> Row {
    let label = |classes: &[&str]| gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).css_classes(classes.to_vec()).build();
    let (name, status) = (label(&["heading"]), label(&["caption", "dim-label", "numeric"]));
    let progress = gtk::ProgressBar::new();
    let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).hexpand(true).valign(gtk::Align::Center).build();
    text.append(&name);
    text.append(&progress);
    text.append(&status);
    let button = || gtk::Button::builder().valign(gtk::Align::Center).css_classes(["flat", "circular"]).build();
    let (pause, stop) = (button(), button());
    let content = gtk::Box::builder().spacing(6).margin_top(8).margin_bottom(8).margin_start(8).margin_end(4).build();
    content.append(&text);
    content.append(&pause);
    content.append(&stop);
    let status_of = move || DOWNLOADS.with_borrow(|all| all.iter().find(|d| d.id == id).map(|d| (d.status, d.path.clone())));
    pause.connect_clicked(move |button| match status_of() {
        Some((IN_PROGRESS, _)) => unsafe { ffi::gb_download_control(id, 1) },
        Some((PAUSED, _)) => unsafe { ffi::gb_download_control(id, 2) },
        Some((COMPLETED, path)) => open(&path, button, true),
        Some(_) => unsafe { ffi::gb_download_control(id, 3) },
        None => {}
    });
    stop.connect_clicked(move |_| if let Some((status, _)) = status_of() {
        unsafe { ffi::gb_download_control(id, if status <= PAUSED { 0 } else { 4 }) };
    });
    Row { row: gtk::ListBoxRow::builder().child(&content).build(), name, status, progress, pause, stop }
}

fn refresh() {
    let size = |bytes: i64| glib::format_size(bytes.max(0) as u64);
    // The handlers of widgets read the downloads, so they are not borrowed for writing here.
    DOWNLOADS.with_borrow(|all| VIEWS.with_borrow_mut(|views| views.retain_mut(|view| {
        let Some(owner) = view.owner.upgrade() else { return false };
        let all: Vec<&Download> = all.iter().filter(|download| !view.only_active || download.status <= PAUSED).collect();
        let button = if view.only_active { view.list.upcast_ref() } else { &owner };
        button.set_visible(!all.is_empty());
        if view.only_active {
        } else if all.iter().any(|download| download.status == IN_PROGRESS) { button.add_css_class("accent") } else { button.remove_css_class("accent") }
        let list = &view.list;
        view.rows.retain(|(id, row)| all.iter().any(|download| download.id == *id) || { list.remove(&row.row); false });
        for (index, download) in all.iter().enumerate() {
            if !view.rows.iter().any(|(id, _)| *id == download.id) {
                let row = new_row(download.id);
                list.insert(&row.row, index as i32);
                view.rows.push((download.id, row));
            }
            let row = &view.rows.iter().find(|(id, _)| *id == download.id).unwrap().1;
            row.name.set_label(&file_name(&download.path));
            row.row.set_activatable(download.status == COMPLETED);
            row.progress.set_visible(download.status <= PAUSED);
            row.progress.set_fraction(if download.total > 0 { (download.received as f64 / download.total as f64).min(1.0) } else { 0.0 });
            let amount = if download.total > 0 { format!("{} of {}", size(download.received), size(download.total)) } else { size(download.received).into() };
            let (status, pause, pause_tip) = match download.status {
                IN_PROGRESS => (amount, "media-playback-pause-symbolic", "Pause"),
                PAUSED => (format!("Paused, {amount}"), "media-playback-start-symbolic", "Resume"),
                COMPLETED => (size(download.received).into(), "folder-open-symbolic", "Show in Folder"),
                CANCELED => ("Cancelled".into(), "view-refresh-symbolic", "Try Again"),
                _ => (download.error.clone().unwrap_or_else(|| "Failed".into()), "view-refresh-symbolic", "Try Again"),
            };
            row.status.set_label(&status);
            row.pause.set_icon_name(pause);
            row.pause.set_tooltip_text(Some(pause_tip));
            row.stop.set_icon_name(if download.status <= PAUSED { "process-stop-symbolic" } else { "list-remove-symbolic" });
            row.stop.set_tooltip_text(Some(if download.status <= PAUSED { "Cancel" } else { "Remove From List" }));
        }
        true
    })));
}
