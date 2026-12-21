mod cards;
mod favorites;

use super::{Ui, button};
use crate::roblox::games::{self, Game, Page};
use adw::{gio, glib, gtk, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

struct Selector {
    ui: Weak<Ui>,
    dialog: glib::WeakRef<adw::Dialog>,
    search: gtk::SearchEntry,
    saved: gtk::ToggleButton,
    list: gtk::ToggleButton,
    grid: gtk::FlowBox,
    scroll: gtk::ScrolledWindow,
    status: gtk::Label,
    previous: gtk::Button,
    next: gtk::Button,
    copy: gtk::Button,
    favorite: gtk::Button,
    apply: gtk::Button,
    session: RefCell<String>,
    pages: RefCell<Vec<Page>>,
    index: Cell<usize>,
    visible: RefCell<Vec<Game>>,
    request: RefCell<Option<glib::JoinHandle<()>>>,
    textures: RefCell<std::collections::HashMap<i64, gtk::gdk::Texture>>,
    images: RefCell<Vec<glib::JoinHandle<()>>>,
}

pub(super) fn open(ui: &Rc<Ui>) {
    present(ui);
}

fn present(ui: &Rc<Ui>) -> Rc<Selector> {
    let dialog = adw::Dialog::builder()
        .title("Games Selector")
        .content_width(640)
        .content_height(460)
        .build();
    let header = adw::HeaderBar::new();
    let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    tabs.add_css_class("ram-game-tabs");
    let browse = gtk::ToggleButton::with_label("Browse");
    let saved = gtk::ToggleButton::with_label("Favorites");
    saved.set_group(Some(&browse));
    browse.set_active(true);
    tabs.append(&browse);
    tabs.append(&saved);
    header.set_title_widget(Some(&tabs));
    let list = gtk::ToggleButton::builder()
        .icon_name("view-list-symbolic")
        .tooltip_text("List view")
        .build();
    header.pack_end(&list);

    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_start(12)
        .margin_end(12)
        .margin_top(6)
        .margin_bottom(12)
        .build();
    let search = gtk::SearchEntry::builder()
        .placeholder_text("Search Roblox games")
        .build();
    let add = gtk::Button::with_label("Add Favorite Game");
    add.set_visible(false);
    body.append(&search);
    body.append(&add);
    let status = gtk::Label::builder()
        .xalign(0.)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dim-label"])
        .build();
    body.append(&status);
    let grid = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .activate_on_single_click(false)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(5)
        .valign(gtk::Align::Start)
        .column_spacing(4)
        .row_spacing(6)
        .build();
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&grid)
        .build();
    body.append(&scroll);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let previous = button("go-previous-symbolic", "Previous page");
    let next = button("go-next-symbolic", "Next page");
    let copy = button("edit-copy-symbolic", "Copy Place ID");
    let favorite = button("non-starred-symbolic", "Add to favorites");
    let apply = gtk::Button::with_label("Apply to Field");
    apply.add_css_class("suggested-action");
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    bar.append(&previous);
    bar.append(&next);
    bar.append(&spacer);
    bar.append(&copy);
    bar.append(&favorite);
    bar.append(&apply);
    body.append(&bar);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&body));
    dialog.set_child(Some(&view));
    let picker = Rc::new(Selector {
        ui: Rc::downgrade(ui),
        dialog: dialog.downgrade(),
        search,
        saved,
        list,
        grid,
        scroll,
        status,
        previous,
        next,
        copy,
        favorite,
        apply,
        session: Default::default(),
        pages: Default::default(),
        index: Default::default(),
        visible: Default::default(),
        request: Default::default(),
        textures: Default::default(),
        images: Default::default(),
    });
    picker.bind(&add);
    dialog.present(Some(&ui.window));
    picker.search.grab_focus();
    picker.search(false);
    dialog.connect_closed(glib::clone!(
        #[strong]
        picker,
        move |_| picker.cancel()
    ));
    picker
}

impl Selector {
    fn bind(self: &Rc<Self>, add: &gtk::Button) {
        let picker = self;
        self.search.connect_changed(glib::clone!(
            #[weak]
            picker,
            move |_| picker.search(true)
        ));
        self.search.connect_activate(glib::clone!(
            #[weak]
            picker,
            move |_| picker.search(false)
        ));
        self.saved.connect_toggled(glib::clone!(
            #[weak]
            picker,
            #[weak]
            add,
            move |tab| {
                let saved = tab.is_active();
                picker.cancel();
                picker.search.set_visible(!saved);
                picker.previous.set_visible(!saved);
                picker.next.set_visible(!saved);
                add.set_visible(saved);
                if saved {
                    picker.show_favorites();
                } else if picker.pages.borrow().is_empty() {
                    picker.search(false);
                } else {
                    picker.show_page(picker.index.get());
                }
            }
        ));
        self.list.connect_toggled(glib::clone!(
            #[weak]
            picker,
            move |toggle| {
                let list = toggle.is_active();
                toggle.set_icon_name(if list {
                    "view-grid-symbolic"
                } else {
                    "view-list-symbolic"
                });
                toggle.set_tooltip_text(Some(if list { "Grid view" } else { "List view" }));
                picker
                    .grid
                    .set_max_children_per_line(if list { 1 } else { 5 });
                picker.render();
            }
        ));
        self.previous.connect_clicked(glib::clone!(
            #[weak]
            picker,
            move |_| picker.show_page(picker.index.get().saturating_sub(1))
        ));
        self.next.connect_clicked(glib::clone!(
            #[weak]
            picker,
            move |_| {
                let index = picker.index.get() + 1;
                if index < picker.pages.borrow().len() {
                    picker.show_page(index);
                } else {
                    let token = picker.pages.borrow()[index - 1].next.clone();
                    picker.load(token, false);
                }
            }
        ));
        add.connect_clicked(glib::clone!(
            #[weak]
            picker,
            move |_| picker.add_dialog()
        ));
        self.grid.connect_selected_children_changed(glib::clone!(
            #[weak]
            picker,
            move |_| picker.selection_changed()
        ));
        self.grid.connect_child_activated(glib::clone!(
            #[weak]
            picker,
            move |_, child| picker.apply(child.index())
        ));
        self.apply.connect_clicked(glib::clone!(
            #[weak]
            picker,
            move |_| {
                if let Some(child) = picker.grid.selected_children().first() {
                    picker.apply(child.index());
                }
            }
        ));
        self.copy.connect_clicked(glib::clone!(
            #[weak]
            picker,
            move |_| picker.copy_id()
        ));
        self.favorite.connect_clicked(glib::clone!(
            #[weak]
            picker,
            move |_| picker.toggle_favorite()
        ));
    }

    fn selection_changed(&self) {
        let selected = self.selected();
        self.copy.set_sensitive(selected.is_some());
        self.apply.set_sensitive(selected.is_some());
        self.update_favorite(selected.as_ref());
    }

    fn selected(&self) -> Option<Game> {
        let index = self.grid.selected_children().first()?.index();
        self.visible.borrow().get(index as usize).cloned()
    }

    fn apply(&self, index: i32) {
        if let Some(game) = self.visible.borrow().get(index as usize)
            && let Some(ui) = self.ui.upgrade()
            && let Some(dialog) = self.dialog.upgrade()
        {
            let kind = if game.server.is_empty() {
                "public game"
            } else {
                "private server"
            };
            super::Level::Info.log(format!("Selected {kind} at place {}.", game.place));
            ui.join.place.set_text(&game.place.to_string());
            ui.join.private.set_text(&game.server);
            dialog.close();
        }
    }

    fn copy_id(&self) {
        if let Some(game) = self.selected() {
            self.grid.clipboard().set_text(&game.place.to_string());
            self.status.set_label("Place ID copied");
        }
    }

    fn cancel(&self) {
        if let Some(task) = self.request.take() {
            task.abort();
        }
        self.cancel_images();
    }

    fn search(self: &Rc<Self>, delay: bool) {
        self.cancel();
        self.pages.borrow_mut().clear();
        self.session.replace(glib::uuid_string_random().to_string());
        self.index.set(0);
        self.visible.borrow_mut().clear();
        self.render();
        self.load(String::new(), delay);
    }

    fn load(self: &Rc<Self>, token: String, delay: bool) {
        let query = self.search.text().trim().to_owned();
        let session = self.session.borrow().clone();
        self.status.set_label(if query.is_empty() {
            "Loading popular games…"
        } else {
            "Searching…"
        });
        self.previous.set_sensitive(false);
        self.next.set_sensitive(false);
        let weak = Rc::downgrade(self);
        let task = glib::spawn_future_local(async move {
            if delay {
                glib::timeout_future(Duration::from_millis(350)).await;
            }
            let result = gio::spawn_blocking(move || games::browse(&query, &session, &token)).await;
            let Some(picker) = weak.upgrade() else { return };
            let index = picker.pages.borrow().len();
            match result.unwrap_or(Err("Could not load games.")) {
                Ok(pages) if pages.is_empty() => {
                    picker.status.set_label(if index == 0 {
                        "No games found"
                    } else {
                        "No more games"
                    });
                    picker.previous.set_sensitive(index > 1);
                    if let Some(last) = picker.pages.borrow_mut().last_mut() {
                        last.next.clear();
                    }
                }
                Ok(pages) => {
                    picker.pages.borrow_mut().extend(pages);
                    picker.show_page(index);
                }
                Err(message) => {
                    super::Level::Warning.log(message);
                    picker.status.set_label(message);
                    picker.previous.set_sensitive(index > 1);
                    picker.next.set_sensitive(index > 0);
                }
            }
        });
        self.request.replace(Some(task));
    }

    fn show_page(self: &Rc<Self>, index: usize) {
        let pages = self.pages.borrow();
        let Some(page) = pages.get(index) else { return };
        self.previous.set_sensitive(index > 0);
        self.next
            .set_sensitive(index + 1 < pages.len() || !page.next.is_empty());
        let title = if self.search.text().trim().is_empty() {
            "Popular games"
        } else {
            "Search results"
        };
        self.status
            .set_label(&format!("{title}    Page {}", index + 1));
        self.index.set(index);
        self.grid.unselect_all();
        self.visible.replace(page.games.clone());
        self.render();
    }
}

#[cfg(test)]
mod tests;
