use super::{Game, Selector, games};
use crate::roblox;
use adw::{gio, glib, gtk, prelude::*};
use std::rc::Rc;

impl Selector {
    pub(super) fn cancel_images(&self) {
        for task in self.images.take() {
            task.abort();
        }
    }

    pub(super) fn render(self: &Rc<Self>) {
        self.cancel_images();
        let selected = self.grid.selected_children().first().map(|row| row.index());
        while let Some(row) = self.grid.child_at_index(0) {
            self.grid.remove(&row);
        }
        let mut icons = Vec::new();
        let mut textures = self.textures.take();
        for game in self.visible.borrow().iter() {
            let (card, image) = self.card(game);
            self.grid.insert(&card, -1);
            if let Some(id) = game.universe {
                if let Some(texture) = textures.remove(&id) {
                    self.textures.borrow_mut().insert(id, texture);
                }
                if let Some(texture) = self.textures.borrow().get(&id) {
                    image.set_paintable(Some(texture));
                } else {
                    icons.push((id, image));
                }
            }
        }
        if let Some(index) = selected
            && let Some(row) = self.grid.child_at_index(index)
        {
            self.grid.select_child(&row);
        }
        self.selection_changed();
        self.scroll.vadjustment().set_value(0.);
        for batch in icons.chunks(games::PAGE_SIZE) {
            let batch = batch.to_vec();
            let weak = Rc::downgrade(self);
            let task = glib::spawn_future_local(async move {
                let ids = batch.iter().map(|(id, _)| *id).collect::<Vec<_>>();
                let Ok(urls) = gio::spawn_blocking(move || games::icons(&ids)).await else {
                    return;
                };
                let Some(picker) = weak.upgrade() else { return };
                for offset in 0..4 {
                    let jobs: Vec<_> = batch
                        .iter()
                        .skip(offset)
                        .step_by(4)
                        .filter_map(|(id, image)| Some((*id, urls.get(id)?.clone(), image.clone())))
                        .collect();
                    let weak = Rc::downgrade(&picker);
                    picker
                        .images
                        .borrow_mut()
                        .push(glib::spawn_future_local(async move {
                            for (id, url, image) in jobs {
                                let Ok(Some(data)) =
                                    gio::spawn_blocking(move || roblox::download(&url)).await
                                else {
                                    continue;
                                };
                                if data.starts_with(b"\x89PNG\r\n\x1a\n")
                                    && data.get(16..24) == Some(&[0, 0, 0, 150, 0, 0, 0, 150])
                                    && let Ok(texture) = gtk::gdk::Texture::from_bytes(
                                        &glib::Bytes::from_owned(data),
                                    )
                                {
                                    image.set_paintable(Some(&texture));
                                    if let Some(picker) = weak.upgrade() {
                                        picker.textures.borrow_mut().insert(id, texture);
                                    }
                                }
                            }
                        }));
                }
            });
            self.images.borrow_mut().push(task);
        }
    }

    fn card(self: &Rc<Self>, game: &Game) -> (gtk::FlowBoxChild, gtk::Image) {
        let list = self.list.is_active();
        let card = gtk::FlowBoxChild::new();
        let layout = gtk::Box::new(
            if list {
                gtk::Orientation::Horizontal
            } else {
                gtk::Orientation::Vertical
            },
            6,
        );
        let image = gtk::Image::from_icon_name("applications-games-symbolic");
        image.set_pixel_size(if list { 40 } else { 96 });
        layout.append(&image);
        let labels = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let title = gtk::Label::builder()
            .label(&game.title)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(12)
            .hexpand(true)
            .xalign(if list { 0. } else { 0.5 })
            .build();
        labels.append(&title);
        let private = !game.server.is_empty();
        let detail = if private {
            format!("Private server    {}", game.place)
        } else {
            format!("Place ID {}", game.place)
        };
        if list || private {
            let subtitle = gtk::Label::builder()
                .label(if list { &detail } else { "Private server" })
                .xalign(if list { 0. } else { 0.5 })
                .css_classes(["dim-label", "caption"])
                .build();
            labels.append(&subtitle);
        }
        layout.append(&labels);
        card.set_child(Some(&layout));
        card.set_tooltip_text(Some(&format!("{}\n{detail}", game.title)));
        let click = gtk::GestureClick::new();
        click.set_button(3);
        let picker = self;
        click.connect_pressed(glib::clone!(
            #[weak]
            card,
            #[weak]
            picker,
            move |_, _, x, y| {
                picker.grid.select_child(&card);
                let menu = gtk::Popover::new();
                let actions = gtk::Box::new(gtk::Orientation::Vertical, 2);
                for action in [&picker.copy, &picker.favorite] {
                    let button =
                        gtk::Button::with_label(&action.tooltip_text().unwrap_or_default());
                    button.add_css_class("flat");
                    button.connect_clicked(glib::clone!(
                        #[weak]
                        menu,
                        #[weak]
                        action,
                        move |_| {
                            menu.popdown();
                            action.emit_clicked();
                        }
                    ));
                    actions.append(&button);
                }
                menu.set_child(Some(&actions));
                menu.set_parent(&card);
                menu.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                menu.connect_closed(|popover| popover.unparent());
                menu.popup();
            }
        ));
        card.add_controller(click);
        (card, image)
    }
}
