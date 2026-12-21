use super::Ui;
use crate::nightcap::Destination;
use adw::{gio, glib, gtk, prelude::*};
use anyhow::Result;
use gtk::gdk;
use std::cell::RefCell;
use std::rc::Rc;

pub(super) struct JoinOptions {
    pub(super) place: adw::EntryRow,
    pub(super) private: adw::EntryRow,
}

impl JoinOptions {
    pub(super) fn new(group: &adw::PreferencesGroup, window: &adw::ApplicationWindow) -> Self {
        let place = adw::EntryRow::builder()
            .title("Place ID")
            .input_purpose(gtk::InputPurpose::Digits)
            .build();
        let private = adw::EntryRow::builder()
            .title("Private server ID / link")
            .tooltip_text("Optional private server code or Roblox invite link")
            .build();

        for entry in [&place, &private] {
            configure_editing(entry, window);
        }
        group.add(&place);
        group.add(&private);
        Self { place, private }
    }

    pub(super) fn destination(&self) -> Result<Destination> {
        if self.private.text().trim().is_empty() {
            Destination::place(&self.place.text())
        } else {
            Destination::private(&self.place.text(), &self.private.text())
        }
    }
}

fn configure_editing(entry: &adw::EntryRow, window: &adw::ApplicationWindow) {
    let original = Rc::new(RefCell::new(glib::GString::default()));
    let focus = gtk::EventControllerFocus::new();
    focus.connect_enter(glib::clone!(
        #[weak]
        entry,
        #[strong]
        original,
        move |_| *original.borrow_mut() = entry.text()
    ));
    entry.add_controller(focus);

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        entry,
        #[weak]
        window,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, _| {
            match key {
                gdk::Key::Escape => entry.set_text(&original.borrow()),
                gdk::Key::Return | gdk::Key::KP_Enter => (),
                gdk::Key::BackSpace
                    if entry.position() == 0 && entry.selection_bounds().is_none() =>
                {
                    return glib::Propagation::Stop;
                }
                _ => return glib::Propagation::Proceed,
            }
            GtkWindowExt::set_focus(&window, gtk::Widget::NONE);
            glib::Propagation::Stop
        }
    ));
    entry.add_controller(keys);

    let click = gtk::GestureClick::new();
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(glib::clone!(
        #[weak]
        entry,
        #[weak]
        window,
        move |_, _, x, y| {
            if GtkWindowExt::focus(&window).is_some_and(|widget| widget.is_ancestor(&entry))
                && !window
                    .pick(x, y, gtk::PickFlags::DEFAULT)
                    .is_some_and(|widget| widget == entry || widget.is_ancestor(&entry))
            {
                GtkWindowExt::set_focus(&window, gtk::Widget::NONE);
            }
        }
    ));
    window.add_controller(click);
}

impl Ui {
    fn launch_selection(&self) -> Vec<i64> {
        let buttons = self.launch_buttons.borrow();
        self.selected_ids()
            .into_iter()
            .filter(|id| buttons.contains_key(id))
            .collect()
    }

    fn launch_from_row(self: &Rc<Self>, id: i64, destination: Result<Destination>) {
        let result = destination.and_then(|target| {
            let selected = self.launch_selection();
            if selected.contains(&id) {
                self.launch_profiles(&selected, target)
            } else {
                self.launch_profiles(&[id], target)
            }
        });
        if let Err(error) = result {
            self.error(&error.to_string());
        }
    }

    pub(super) fn launch_group(self: &Rc<Self>, group: i64) -> Result<()> {
        let ids = self.db.members(group)?.into_iter().collect::<Vec<_>>();
        super::Level::Info.log(format!(
            "Launch requested for group {group} with {} profiles.",
            ids.len()
        ));
        self.launch_profiles(&ids, self.join.destination()?)
    }

    pub(super) fn launch_button(
        self: &Rc<Self>,
        id: i64,
        actions: &gio::SimpleActionGroup,
    ) -> adw::SplitButton {
        let menu = gio::Menu::new();
        let home = gio::SimpleAction::new("home", None);
        let weak = Rc::downgrade(self);
        home.connect_activate(move |_, _| {
            if let Some(ui) = weak.upgrade() {
                ui.launch_from_row(id, Ok(Destination::Home));
            }
        });
        actions.add_action(&home);
        menu.append(Some("Launch Roblox Home"), Some("profile.home"));

        let join = gio::SimpleAction::new("user", None);
        let weak = Rc::downgrade(self);
        join.connect_activate(move |_, _| {
            if let Some(ui) = weak.upgrade() {
                ui.join_user(id);
            }
        });
        actions.add_action(&join);
        menu.append(Some("Join User"), Some("profile.user"));

        let button = adw::SplitButton::builder()
            .label("Launch")
            .css_classes(["ram-launch"])
            .dropdown_tooltip("Launch options")
            .menu_model(&menu)
            .valign(gtk::Align::Center)
            .build();
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.launch_from_row(id, ui.join.destination());
            }
        });
        button
    }

    fn join_user(self: &Rc<Self>, id: i64) {
        let dialog = adw::AlertDialog::builder().heading("Join User").build();
        let fields = adw::PreferencesGroup::new();
        let target = adw::EntryRow::builder()
            .title("Username or User ID")
            .activates_default(true)
            .build();
        fields.add(&target);
        dialog.set_extra_child(Some(&fields));
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("launch", "Launch");
        dialog.set_close_response("cancel");
        dialog.set_default_response(Some("launch"));
        dialog.set_response_appearance("launch", adw::ResponseAppearance::Suggested);

        let weak = Rc::downgrade(self);
        let entry = target.clone();
        dialog.connect_response(Some("launch"), move |_, _| {
            if let Some(ui) = weak.upgrade() {
                ui.launch_from_row(id, Destination::user(&entry.text()));
            }
        });
        dialog.present(Some(&self.window));
        target.grab_focus();
    }
}
