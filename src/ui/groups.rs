use super::{Level, Ui, button};
use adw::{gio, gtk, prelude::*};
use std::rc::Rc;

impl Ui {
    pub(super) fn render_groups(self: &Rc<Self>, groups: &[(i64, String)]) {
        while let Some(child) = self.group_bar.first_child() {
            self.group_bar.remove(&child);
        }
        self.group_tab(None, "All");
        for (id, name) in groups {
            self.group_tab(Some(*id), name);
        }
        let add = button("list-add-symbolic", "New group");
        let weak = Rc::downgrade(self);
        add.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.edit_group(None, "");
            }
        });
        self.group_bar.append(&add);
    }

    fn group_tab(self: &Rc<Self>, id: Option<i64>, name: &str) {
        let tab = gtk::Button::with_label(name);
        tab.add_css_class(if self.active_group.get() == id {
            "suggested-action"
        } else {
            "flat"
        });
        let weak = Rc::downgrade(self);
        tab.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.rows.unselect_all();
                ui.selection_anchor.set(None);
                ui.active_group.set(id);
                ui.refresh();
            }
        });
        self.group_bar.append(&tab);
        if let Some(id) = id
            && self.active_group.get() == Some(id)
        {
            let menu = gio::Menu::new();
            let actions = gio::SimpleActionGroup::new();
            for (key, title) in [
                ("launch", "Launch group"),
                ("stop", "Stop group"),
                ("rename", "Rename group"),
                ("delete", "Delete group"),
            ] {
                let action = gio::SimpleAction::new(key, None);
                let weak = Rc::downgrade(self);
                let name = name.to_owned();
                action.connect_activate(move |_, _| {
                    if let Some(ui) = weak.upgrade() {
                        let result = match key {
                            "launch" => ui.launch_group(id),
                            "stop" => ui.stop_group(id),
                            "rename" => return ui.edit_group(Some(id), &name),
                            _ => return ui.delete_group(id, &name),
                        };
                        if let Err(error) = result {
                            ui.error(&error.to_string());
                        }
                    }
                });
                actions.add_action(&action);
                menu.append(Some(title), Some(&format!("group.{key}")));
            }
            let options = gtk::MenuButton::builder()
                .menu_model(&menu)
                .tooltip_text("Group options")
                .css_classes(["flat"])
                .build();
            options.insert_action_group("group", Some(&actions));
            self.group_bar.append(&options);
        }
    }

    fn edit_group(self: &Rc<Self>, id: Option<i64>, name: &str) {
        let heading = if id.is_some() {
            "Rename group"
        } else {
            "New group"
        };
        let dialog = adw::AlertDialog::builder().heading(heading).build();
        let entry = gtk::Entry::builder()
            .text(name)
            .placeholder_text("Group name")
            .activates_default(true)
            .build();
        dialog.set_extra_child(Some(&entry));
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("save", "Save");
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        let weak = Rc::downgrade(self);
        dialog.connect_response(Some("save"), move |_, _| {
            if let Some(ui) = weak.upgrade() {
                match ui.db.save_group(id, &entry.text()) {
                    Ok(group) => {
                        let action = if id.is_some() { "Renamed" } else { "Created" };
                        Level::Success.log(format!("{action} group {group}."));
                        ui.refresh();
                    }
                    Err(error) => ui.error(&error.to_string()),
                }
            }
        });
        dialog.present(Some(&self.window));
    }

    fn delete_group(self: &Rc<Self>, id: i64, name: &str) {
        let dialog = adw::AlertDialog::builder()
            .heading("Delete group?")
            .body_use_markup(false)
            .body(format!(
                "Deleting “{name}” keeps its profiles, sign-ins and other group memberships."
            ))
            .build();
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("delete", "Delete");
        dialog.set_close_response("cancel");
        dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        let weak = Rc::downgrade(self);
        dialog.connect_response(Some("delete"), move |_, _| {
            if let Some(ui) = weak.upgrade() {
                match ui.db.delete_group(id) {
                    Ok(()) => {
                        Level::Success.log(format!("Deleted group {id}."));
                        ui.active_group.set(None);
                        ui.refresh();
                    }
                    Err(error) => ui.error(&error.to_string()),
                }
            }
        });
        dialog.present(Some(&self.window));
    }

    pub(super) fn bind_membership_menu(
        self: &Rc<Self>,
        button: &gtk::MenuButton,
        id: i64,
        groups: &[(i64, String)],
        actions: &gio::SimpleActionGroup,
    ) {
        let Some(menu) = button.popover() else { return };
        let weak = Rc::downgrade(self);
        let groups: Vec<_> = groups.iter().map(|(group, _)| *group).collect();
        let actions = actions.clone();
        menu.connect_show(move |_| {
            let Some(ui) = weak.upgrade() else { return };
            let ids = ui.moving_ids(id);
            for group in &groups {
                let Ok(members) = ui.db.members(*group) else {
                    continue;
                };
                for (prefix, member) in [("group", false), ("ungroup", true)] {
                    if let Some(action) = actions
                        .lookup_action(&format!("{prefix}-{group}"))
                        .and_downcast::<gio::SimpleAction>()
                    {
                        action.set_enabled(ids.iter().any(|id| members.contains(id) == member));
                    }
                }
            }
        });
    }

    pub(super) fn group_actions(
        self: &Rc<Self>,
        id: i64,
        groups: &[(i64, String)],
        actions: &gio::SimpleActionGroup,
        menu: &gio::Menu,
    ) {
        if groups.is_empty() {
            return;
        }
        for (member, title, prefix) in [
            (true, "Add to group", "group"),
            (false, "Remove from group", "ungroup"),
        ] {
            let submenu = gio::Menu::new();
            for &(group, ref label) in groups {
                let key = format!("{prefix}-{group}");
                let action = gio::SimpleAction::new(&key, None);
                let weak = Rc::downgrade(self);
                action.connect_activate(move |_, _| {
                    if let Some(ui) = weak.upgrade() {
                        let ids = ui.moving_ids(id);
                        match ui.db.set_membership(&ids, group, member) {
                            Ok(()) => {
                                let action = if member { "Added to" } else { "Removed from" };
                                Level::Success
                                    .log(format!("{action} group {group}. Profile IDs {ids:?}."));
                                ui.refresh();
                            }
                            Err(error) => ui.error(&error.to_string()),
                        }
                    }
                });
                actions.add_action(&action);
                submenu.append(Some(label), Some(&format!("profile.{key}")));
            }
            menu.append_submenu(Some(title), &submenu);
        }
    }
}
