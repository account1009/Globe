// SPDX-License-Identifier: GPL-3.0-or-later
//! Menus of the things in a list, such as a bookmark or a closed tab.
use gtk::{gdk, gio, glib, prelude::*};
use std::rc::Rc;

pub type Item = (&'static str, Box<dyn Fn()>);

/// A button that opens a menu, which is made when it is needed. A right click or a long touch on the whole thing opens it too.
pub fn button(whole: &impl IsA<gtk::Widget>, items: impl Fn() -> Vec<Vec<Item>> + 'static) -> gtk::MenuButton {
    let button = gtk::MenuButton::builder().icon_name("view-more-symbolic").tooltip_text("More").valign(gtk::Align::Center).css_classes(["flat", "circular"]).build();
    button.set_create_popup_func(move |button| {
        let (menu, actions) = (gio::Menu::new(), gio::SimpleActionGroup::new());
        for section in items() {
            let part = gio::Menu::new();
            for (label, run) in section {
                let name = format!("{}-{}", menu.n_items(), part.n_items());
                let action = gio::SimpleAction::new(&name, None);
                // The thing may go away with it, and the menu that is in it has to close first.
                let run: Rc<dyn Fn()> = run.into();
                action.connect_activate(move |_, _| { let run = run.clone(); glib::idle_add_local_once(move || run()); });
                actions.add_action(&action);
                part.append(Some(label), Some(&format!("item.{name}")));
            }
            menu.append_section(None, &part);
        }
        let popover = gtk::PopoverMenu::from_model(Some(&menu));
        popover.insert_action_group("item", Some(&actions));
        button.set_popover(Some(&popover));
    });
    let click = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).propagation_phase(gtk::PropagationPhase::Capture).build();
    let weak = button.downgrade();
    click.connect_pressed(|click, _, _, _| { click.set_state(gtk::EventSequenceState::Claimed); });
    // Were it open before, letting go of the button would choose what is under the pointer.
    click.connect_released(move |_, _, _, _| if let Some(button) = weak.upgrade() { button.popup() });
    whole.add_controller(click);
    let hold = gtk::GestureLongPress::builder().touch_only(true).build();
    let weak = button.downgrade();
    hold.connect_pressed(move |hold, _, _| if let Some(button) = weak.upgrade() {
        hold.set_state(gtk::EventSequenceState::Claimed);
        button.popup();
    });
    whole.add_controller(hold);
    button
}

pub fn copy(widget: &impl IsA<gtk::Widget>, text: &str) {
    widget.clipboard().set_text(text);
}
