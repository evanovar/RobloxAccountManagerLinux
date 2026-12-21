use super::{Game, Selector};
use crate::logging::Level;
use crate::{nightcap::Destination, roblox};
use adw::{gio, glib, gtk, prelude::*};
use std::rc::Rc;

impl Selector {
    pub(super) fn update_favorite(&self, game: Option<&Game>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let saved = match game.map(|game| ui.db.is_favorite(game)).transpose() {
            Ok(saved) => saved,
            Err(error) => {
                self.status.set_label(&error.to_string());
                None
            }
        };
        let (icon, tip) = if saved == Some(true) {
            ("starred-symbolic", "Remove from favorites")
        } else {
            ("non-starred-symbolic", "Add to favorites")
        };
        self.favorite.set_sensitive(saved.is_some());
        self.favorite.set_icon_name(icon);
        self.favorite.set_tooltip_text(Some(tip));
        self.favorite
            .update_property(&[gtk::accessible::Property::Label(tip)]);
    }

    pub(super) fn toggle_favorite(self: &Rc<Self>) {
        let (Some(game), Some(ui)) = (self.selected(), self.ui.upgrade()) else {
            return;
        };
        let result = ui.db.is_favorite(&game).and_then(|saved| {
            if saved {
                ui.db.remove_favorite(&game)?;
                Level::Success.log(format!("Removed place {} from favorites.", game.place));
                Ok("Removed from favorites")
            } else {
                ui.db.save_favorite(&game)?;
                Level::Success.log(format!("Added place {} to favorites.", game.place));
                Ok("Added to favorites")
            }
        });
        match result {
            Ok(_) if self.saved.is_active() => self.show_favorites(),
            Ok(message) => {
                self.update_favorite(Some(&game));
                self.status.set_label(message);
            }
            Err(error) => self.status.set_label(&error.to_string()),
        }
    }

    pub(super) fn show_favorites(self: &Rc<Self>) {
        self.cancel();
        self.grid.unselect_all();
        let Some(ui) = self.ui.upgrade() else { return };
        let games = match ui.db.favorites() {
            Ok(games) => games,
            Err(error) => {
                self.visible.borrow_mut().clear();
                self.render();
                self.status.set_label(&error.to_string());
                return;
            }
        };
        self.status.set_label(if games.is_empty() {
            "No favorites yet. Add a game here or from Browse."
        } else {
            "Favorite games"
        });
        let mut missing: Vec<_> = games
            .iter()
            .filter(|game| game.universe.is_none())
            .map(|game| game.place)
            .collect();
        missing.sort_unstable();
        missing.dedup();
        self.visible.replace(games);
        self.render();
        if missing.is_empty() {
            return;
        }
        let weak = Rc::downgrade(self);
        let task = glib::spawn_future_local(async move {
            for place in missing {
                let Ok(Some((universe, title))) =
                    gio::spawn_blocking(move || roblox::game_details(place)).await
                else {
                    continue;
                };
                let Some(picker) = weak.upgrade() else { return };
                let Some(ui) = picker.ui.upgrade() else {
                    return;
                };
                if let Err(error) = ui.db.resolve_favorite(place, universe, &title) {
                    picker.status.set_label(&error.to_string());
                    continue;
                }
                for game in picker
                    .visible
                    .borrow_mut()
                    .iter_mut()
                    .filter(|g| g.place == place)
                {
                    game.universe = Some(universe);
                    game.title.clone_from(&title);
                }
                picker.render();
            }
        });
        self.request.replace(Some(task));
    }

    pub(super) fn add_dialog(self: &Rc<Self>) {
        let Some(parent) = self.dialog.upgrade() else {
            return;
        };
        let Some(ui) = self.ui.upgrade() else { return };
        let dialog = adw::AlertDialog::builder()
            .heading("Add Favorite Game")
            .build();
        let fields = adw::PreferencesGroup::new();
        let place = adw::EntryRow::builder()
            .title("Place ID")
            .input_purpose(gtk::InputPurpose::Digits)
            .build();
        let server = adw::EntryRow::builder()
            .title("Private server ID / link (optional)")
            .build();
        place.set_text(&ui.join.place.text());
        server.set_text(&ui.join.private.text());
        fields.add(&place);
        fields.add(&server);
        dialog.set_extra_child(Some(&fields));
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("add", "Add");
        dialog.set_response_appearance("add", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("add"));
        dialog.set_close_response("cancel");
        let validate = glib::clone!(
            #[weak]
            dialog,
            #[weak]
            place,
            #[weak]
            server,
            move || {
                let valid = matches!(Destination::place(&place.text()), Ok(Destination::Place(_)))
                    && (server.text().trim().is_empty()
                        || Destination::private(&place.text(), &server.text()).is_ok());
                dialog.set_response_enabled("add", valid);
            }
        );
        validate();
        for entry in [&place, &server] {
            let validate = validate.clone();
            entry.connect_changed(move |_| validate());
        }
        let picker = self;
        dialog.connect_response(
            Some("add"),
            glib::clone!(
                #[weak]
                picker,
                move |_, _| {
                    let Ok(Destination::Place(id)) = Destination::place(&place.text()) else {
                        return;
                    };
                    let Some(ui) = picker.ui.upgrade() else {
                        return;
                    };
                    let game = Game {
                        place: id,
                        server: server.text().trim().to_owned(),
                        title: format!("Place {id}"),
                        universe: None,
                    };
                    match ui.db.save_favorite(&game) {
                        Ok(()) => {
                            Level::Success.log(format!("Added place {id} to favorites."));
                            picker.show_favorites();
                        }
                        Err(error) => picker.status.set_label(&error.to_string()),
                    }
                }
            ),
        );
        dialog.present(Some(&parent));
    }
}
