use super::{Level, Session, Ui};
use crate::storage::Profile;
use adw::{gtk, prelude::*};
use anyhow::Result;
use gtk::{gio, glib};
use std::rc::Rc;

impl Ui {
    pub(super) fn edit(self: &Rc<Self>, profile: &Profile) {
        let id = profile.id;
        let dialog = adw::AlertDialog::builder().heading("Edit profile").build();
        let group = adw::PreferencesGroup::new();
        let name = adw::EntryRow::builder()
            .title("Profile name")
            .activates_default(true)
            .build();
        let notes = adw::EntryRow::builder()
            .title("Notes (optional)")
            .activates_default(true)
            .build();
        group.add(&name);
        group.add(&notes);
        dialog.set_extra_child(Some(&group));

        name.set_text(&profile.name);
        notes.set_text(&profile.notes);
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("save", "Save");
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        let ui = self.clone();
        dialog.connect_response(Some("save"), move |_, _| {
            match ui.db.save(Some(id), &name.text(), &notes.text()) {
                Ok(()) => {
                    Level::Success.log(format!("Updated profile {id}."));
                    ui.refresh();
                }
                Err(e) => ui.error(&e.to_string()),
            }
        });
        dialog.present(Some(&self.window));
    }

    pub(super) fn confirm_remove(self: &Rc<Self>, id: i64, title: &str) {
        let directory = self.db.directory(id);
        let message = format!(
            "This permanently deletes the profile “{title}”. Other profiles keep their shared files.\n\n{}",
            directory.display()
        );
        let dialog = adw::AlertDialog::builder()
            .heading("Remove profile?")
            .body_use_markup(false)
            .body(message)
            .build();
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("remove", "Remove");
        dialog.set_close_response("cancel");
        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        let ui = self.clone();
        dialog.connect_response(Some("remove"), move |_, _| {
            ui.remove_profile(id);
        });
        dialog.present(Some(&self.window));
    }

    fn remove_profile(self: &Rc<Self>, id: i64) {
        if self.sessions.borrow().contains_key(&id) {
            self.notify(Level::Warning, "Close this profile before removing it.");
            return;
        }
        Level::Info.log(format!("Removing profile {id} and its local data."));
        self.sessions.borrow_mut().insert(id, Session::Removing);
        self.refresh();
        let root = self.db.root.clone();
        let ui = self.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || -> Result<bool> {
                let db = crate::storage::Store::open(root)?;
                let mut checked = false;
                db.remove(id, |user| {
                    checked = crate::nightcap::keyring::clear(&db.directory(id))?;
                    if let Some(user) = user {
                        super::avatars::remove(user)?;
                    }
                    Ok(())
                })?;
                Ok(checked)
            })
            .await;
            ui.sessions.borrow_mut().remove(&id);
            ui.refresh();
            match result {
                Ok(Ok(true)) => ui.notify(Level::Success, "Profile removed."),
                Ok(Ok(false)) => ui.notify(
                    Level::Warning,
                    "Profile files removed. No desktop keyring service was available to check.",
                ),
                Ok(Err(error)) => ui.error(&format!("Removal incomplete. {error:#}")),
                Err(_) => ui.error("Removal interrupted. Please retry."),
            }
        });
    }
}
