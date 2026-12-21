use super::{Session, Ui};
use crate::storage::Profile;
use adw::{gio, gtk, prelude::*};
use std::{collections::HashMap, rc::Rc};

fn update_labels<T>(
    buttons: &HashMap<i64, T>,
    selected: &[i64],
    verb: &str,
    set: impl Fn(&T, &str),
) {
    let count = selected
        .iter()
        .filter(|id| buttons.contains_key(id))
        .count();
    let label = format!("{verb} {count} profiles");
    for (id, button) in buttons {
        set(
            button,
            if count > 1 && selected.contains(id) {
                &label
            } else {
                verb
            },
        );
    }
}

impl Ui {
    pub(super) fn update_session_labels(&self) {
        let selected = self.selected_ids();
        update_labels(
            &self.launch_buttons.borrow(),
            &selected,
            "Launch",
            |button, label| {
                if button.label().as_deref() != Some(label) {
                    button.set_label(label);
                }
            },
        );
        update_labels(
            &self.stop_buttons.borrow(),
            &selected,
            "Stop",
            |button, label| {
                if button.label().as_deref() != Some(label) {
                    button.set_label(label);
                }
            },
        );
    }

    pub(super) fn sync_photos(&self, profiles: &[Profile], force: bool) {
        self.photos
            .borrow_mut()
            .sync(profiles, force, &self.sessions.borrow());
    }

    pub(super) fn refresh(self: &Rc<Self>) {
        let profiles = match self.db.list() {
            Ok(profiles) => profiles,
            Err(e) => return self.error(&e.to_string()),
        };
        let groups = match self.db.groups() {
            Ok(groups) => groups,
            Err(error) => return self.error(&error.to_string()),
        };
        self.render_groups(&groups);
        let selected = self.selected_ids();
        self.launch_buttons.borrow_mut().clear();
        self.stop_buttons.borrow_mut().clear();
        while let Some(row) = self.rows.row_at_index(0) {
            self.rows.remove(&row);
        }
        let has_profiles = !profiles.is_empty();
        self.empty.set_visible(!has_profiles);
        self.rows.set_visible(has_profiles);
        self.search.set_visible(has_profiles);
        if !has_profiles {
            self.search.set_text("");
        }
        self.sync_photos(&profiles, false);
        let mut profiles = profiles;
        if let Some(group) = self.active_group.get() {
            match self.db.members(group) {
                Ok(members) => profiles.retain(|profile| members.contains(&profile.id)),
                Err(error) => return self.error(&error.to_string()),
            }
        }
        self.row_ids
            .replace(profiles.iter().map(|profile| profile.id).collect());
        for profile in profiles {
            let id = profile.id;
            let row = self.profile_row(profile, &groups);
            self.rows.append(&row);
            if selected.contains(&id) {
                self.rows.select_row(Some(&row));
            }
        }
        self.update_session_labels();
    }

    fn profile_row(self: &Rc<Self>, profile: Profile, groups: &[(i64, String)]) -> adw::ActionRow {
        let id = profile.id;
        let user = profile.user_id;
        let sessions = self.sessions.borrow();
        let (state, label, enabled) = match sessions.get(&id) {
            None if user.is_none() => ("Not linked", "Sign in", true),
            None => ("Offline", "Launch", true),
            Some(Session::Removing) => ("Removing…", "Remove", false),
            Some(Session::Starting) => ("Starting…", "Launch", false),
            Some(Session::Running(_, None)) => ("Signing in…", "Cancel", true),
            Some(Session::Running(_, Some(_))) => ("Running", "Stop", true),
            Some(Session::Stopping(_)) => ("Stopping…", "Stop", false),
        };
        let state = state.to_owned();
        let subtitle = if profile.notes.is_empty() {
            state
        } else {
            format!("{state}\u{2003}{}", profile.notes)
        };
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .title_lines(1)
            .subtitle_lines(1)
            .build();
        let title = if user.is_none() && profile.name.starts_with("New account ") {
            format!("New account #{id}")
        } else {
            profile.name.clone()
        };
        row.set_title(&title);
        row.set_subtitle(&subtitle);
        row.add_prefix(&self.photos.borrow().widget(&profile));
        self.bind_selection(&row);
        let actions = gio::SimpleActionGroup::new();
        let menu = gio::Menu::new();
        let edit = gio::SimpleAction::new("edit", None);
        let weak = Rc::downgrade(self);
        edit.connect_activate(move |_, _| {
            if let Some(ui) = weak.upgrade() {
                ui.edit(&profile);
            }
        });
        actions.add_action(&edit);
        menu.append(Some("Edit profile"), Some("profile.edit"));

        if user.is_some() && !sessions.contains_key(&id) {
            let login = gio::SimpleAction::new("sign-in", None);
            let weak = Rc::downgrade(self);
            login.connect_activate(move |_, _| {
                if let Some(ui) = weak.upgrade()
                    && let Err(e) = ui.toggle_session(id, None)
                {
                    ui.error(&e.to_string());
                }
            });
            actions.add_action(&login);
            menu.append(Some("Sign in again"), Some("profile.sign-in"));
        }

        self.group_actions(id, groups, &actions, &menu);
        self.bind_reordering(id, &row);

        let remove = gio::SimpleAction::new("remove", None);
        remove.set_enabled(!sessions.contains_key(&id));
        let weak = Rc::downgrade(self);
        let remove_title = title.clone();
        remove.connect_activate(move |_, _| {
            if let Some(ui) = weak.upgrade() {
                ui.confirm_remove(id, &remove_title);
            }
        });
        actions.add_action(&remove);
        let removal = gio::Menu::new();
        removal.append(Some("Remove profile"), Some("profile.remove"));
        menu.append_section(None, &removal);

        let more = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .tooltip_text("Profile actions")
            .menu_model(&menu)
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        self.bind_membership_menu(&more, id, groups, &actions);
        more.update_property(&[gtk::accessible::Property::Label(&format!(
            "Actions for {title}"
        ))]);
        row.add_suffix(&more);
        if user.is_some() && !sessions.contains_key(&id) {
            let launch = self.launch_button(id, &actions);
            self.launch_buttons.borrow_mut().insert(id, launch.clone());
            row.add_suffix(&launch);
        } else {
            let action = gtk::Button::builder()
                .label(label)
                .sensitive(enabled)
                .valign(gtk::Align::Center)
                .build();
            if matches!(label, "Stop" | "Cancel") {
                action.add_css_class("destructive-action");
            }
            let stop = matches!(sessions.get(&id), Some(Session::Running(_, Some(_))));
            if stop {
                self.stop_buttons.borrow_mut().insert(id, action.clone());
            }
            let weak = Rc::downgrade(self);
            action.connect_clicked(move |_| {
                let Some(ui) = weak.upgrade() else { return };
                let result = if stop {
                    ui.stop_profiles(ui.moving_ids(id))
                } else {
                    ui.toggle_session(id, user)
                };
                if let Err(error) = result {
                    ui.error(&format!("{error:#}"));
                }
            });
            row.add_suffix(&action);
        }
        row.insert_action_group("profile", Some(&actions));
        row
    }
}
