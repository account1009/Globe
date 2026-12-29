// SPDX-License-Identifier: GPL-3.0-or-later
//! Asks for the keyboard on the screen of phones and tablets.
//!
//! GTK tells the system about a text field that gets the focus, but only asks for the keyboard after a tap on a field
//! without selected text. That leaves out the fields that Globe itself puts the user into, and those of web pages.
use gtk::{gdk, glib, prelude::*};
use std::cell::Cell;

thread_local! {
    static TOUCHED: Cell<bool> = const { Cell::new(false) };
}

/// Keeps in mind whether a finger was the last thing that was used in the window. Others have a real keyboard.
pub fn watch(window: &impl IsA<gtk::Widget>) {
    let events = gtk::EventControllerLegacy::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
    events.connect_event(|_, event| {
        match event.event_type() {
            gdk::EventType::TouchBegin => TOUCHED.set(true),
            gdk::EventType::ButtonPress | gdk::EventType::KeyPress => TOUCHED.set(false),
            _ => {}
        }
        glib::Propagation::Proceed
    });
    window.add_controller(events);
}

/// Shows the keyboard for a field that has just got the focus, if the user got there with a finger.
pub fn show_for(field: &impl IsA<gtk::Editable>) {
    if !TOUCHED.get() {
        return;
    }
    let Some(text) = field.delegate().and_downcast::<gtk::Text>() else { return };
    // The system has to know of the field first.
    glib::idle_add_local_once(move || if text.has_focus() {
        let controllers = text.observe_controllers();
        let input = (0..controllers.n_items()).filter_map(|index| controllers.item(index).and_downcast::<gtk::EventControllerKey>())
            .find_map(|keys| keys.im_context());
        if let Some(input) = input {
            show(&input);
        }
    });
}

pub fn show(input: &impl IsA<gtk::IMContext>) {
    input.activate_osk(None::<gdk::Event>);
}
