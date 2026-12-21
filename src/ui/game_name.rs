use crate::{nightcap::Destination, roblox};
use adw::{gio, glib, gtk, prelude::*};
use std::{cell::RefCell, rc::Rc, time::Duration};

pub(super) fn label(place: &adw::EntryRow, private: &adw::EntryRow) -> gtk::Label {
    let label = gtk::Label::builder()
        .label("Current: Roblox Home")
        .xalign(0.0)
        .single_line_mode(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dim-label"])
        .build();
    let pending = Rc::new(RefCell::new(None::<glib::JoinHandle<()>>));
    for entry in [place, private] {
        entry.connect_changed(glib::clone!(
            #[weak]
            label,
            #[weak]
            place,
            #[weak]
            private,
            #[strong]
            pending,
            move |changed| {
                if changed == &private && !place.text().trim().is_empty() {
                    return;
                }
                if let Some(task) = pending.borrow_mut().take() {
                    task.abort();
                }
                label.set_tooltip_text(None);
                let id = match Destination::place(&place.text()) {
                    Ok(Destination::Place(id)) => id,
                    Ok(Destination::Home) if private.text().trim().is_empty() => {
                        label.set_label("Current: Roblox Home");
                        return;
                    }
                    Ok(Destination::Home) => match Destination::private("", &private.text()) {
                        Ok(Destination::Private(id, _)) => id,
                        _ => {
                            label.set_label("Current: Private server");
                            return;
                        }
                    },
                    _ => {
                        label.set_label("Current: Invalid Place ID");
                        return;
                    }
                };
                label.set_label("Current: Loading…");
                let task = glib::spawn_future_local(async move {
                    glib::timeout_future(Duration::from_millis(450)).await;
                    let name = gio::spawn_blocking(move || roblox::game_name(id))
                        .await
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| {
                            super::Level::Warning
                                .log(format!("Game name unavailable for place {id}."));
                            format!("Place {id}")
                        });
                    label.set_label(&format!("Current: {name}"));
                    label.set_tooltip_text(Some(&name));
                });
                *pending.borrow_mut() = Some(task);
            }
        ));
    }
    label
}
