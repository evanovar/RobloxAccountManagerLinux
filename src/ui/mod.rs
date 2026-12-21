mod avatars;
mod console;
mod dialogs;
mod game_name;
mod games;
mod groups;
mod launch;
mod ordering;
mod profiles;
mod sessions;
mod settings;
#[cfg(test)]
mod tests;

use crate::{
    logging::Level,
    nightcap::{Nightcap, Process},
    storage::{self, Store},
};
use adw::{gtk, prelude::*};
use anyhow::Result;
use gtk::{gio, glib};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

const WINDOW_WIDTH: i32 = 824;
const JOIN_WIDTH: i32 = 300; // change this to your liking
const APP_ID: &str = "io.github.evanovar.RobloxAccountManagerLinux";

fn display_version() -> String {
    env!("CARGO_PKG_VERSION").replacen('-', "", 1)
}

fn register_icon() {
    gio::resources_register_include!("ram.gresource").expect("Embedded icon resource");
    let display = gtk::gdk::Display::default().expect("GTK display");
    let theme = gtk::IconTheme::for_display(&display);
    theme.add_resource_path("/io/github/evanovar/RobloxAccountManagerLinux/icons");
    gtk::Window::set_default_icon_name(APP_ID);
}

enum Session {
    Removing,
    Starting,
    Running(Process, Option<i64>),
    Stopping(Process),
}

struct Ui {
    db: Store,
    window: adw::ApplicationWindow,
    overlay: adw::ToastOverlay,
    rows: gtk::ListBox,
    row_ids: RefCell<Vec<i64>>,
    stop_buttons: RefCell<HashMap<i64, gtk::Button>>,
    launch_buttons: RefCell<HashMap<i64, adw::SplitButton>>,
    selection_anchor: Cell<Option<i64>>,
    group_bar: gtk::Box,
    active_group: Cell<Option<i64>>,
    search: gtk::SearchEntry,
    add: gtk::Button,
    empty: adw::StatusPage,
    join: launch::JoinOptions,
    photos: RefCell<avatars::Avatars>,
    monitoring: Cell<bool>,
    sessions: RefCell<HashMap<i64, Session>>,
}

fn button(icon: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(tip)
        .valign(gtk::Align::Center)
        .build();
    b.add_css_class("flat");
    b.update_property(&[gtk::accessible::Property::Label(tip)]);
    b
}

impl Ui {
    fn build(app: &adw::Application, db: Store) -> Rc<Self> {
        static ICON: std::sync::Once = std::sync::Once::new();
        ICON.call_once(register_icon);
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Evanovar RAM")
            .default_width(WINDOW_WIDTH)
            .default_height(500)
            .width_request(360)
            .height_request(360)
            .build();
        let style = gtk::CssProvider::new();
        style.load_from_data(
            ".ram-profiles row { min-height: 42px; }
             .ram-profiles row > box { padding-top: 2px; padding-bottom: 2px; }
             .ram-profiles row.insert-before { box-shadow: inset 0 2px @accent_color; }
             .ram-profiles row.insert-after { box-shadow: inset 0 -2px @accent_color; }",
        );
        gtk::style_context_add_provider_for_display(
            &WidgetExt::display(&window),
            &style,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        let profile_style = gtk::CssProvider::new();
        profile_style.load_from_data(
            ".ram-profiles > row:selected {
                 background: alpha(@window_fg_color, 0.18);
                 color: @window_fg_color;
             }
             .ram-game-tabs > button {
                 border-radius: 999px;
             }
             splitbutton.ram-launch {
                 border-radius: 999px;
                 background-color: alpha(currentColor, 0.10);
             }
             splitbutton.ram-launch:hover {
                 background-color: alpha(currentColor, 0.17);
             }
             splitbutton.ram-launch:active {
                 background-color: alpha(currentColor, 0.24);
             }
             splitbutton.ram-launch > separator {
                 background: transparent;
                 min-width: 0;
                 margin: 0;
             }
             splitbutton.ram-launch > button,
             splitbutton.ram-launch > menubutton,
             splitbutton.ram-launch > menubutton > button {
                 margin: 0;
                 background: transparent;
                 box-shadow: none;
                 border-color: transparent;
             }
             splitbutton.ram-launch:dir(ltr) > button,
             splitbutton.ram-launch:dir(rtl) > menubutton > button {
                 border-radius: 999px 0 0 999px;
             }
             splitbutton.ram-launch:dir(ltr) > menubutton > button,
             splitbutton.ram-launch:dir(rtl) > button {
                 border-radius: 0 999px 999px 0;
             }",
        );
        gtk::style_context_add_provider_for_display(
            &WidgetExt::display(&window),
            &profile_style,
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
        let toolbar = adw::ToolbarView::new();
        let header = adw::HeaderBar::new();
        let logo = gtk::Image::from_resource(
            "/io/github/evanovar/RobloxAccountManagerLinux/icons/scalable/apps/io.github.evanovar.RobloxAccountManagerLinux.svg",
        );
        logo.set_pixel_size(28);
        header.pack_start(&logo);
        let settings = button("emblem-system-symbolic", "Settings");
        header.pack_end(&settings);
        let add = gtk::Button::with_label("Add profile");
        add.add_css_class("suggested-action");
        toolbar.add_top_bar(&header);
        let overlay = adw::ToastOverlay::new();
        window.set_content(Some(&toolbar));
        toolbar.set_content(Some(&overlay));
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        overlay.set_child(Some(&scroll));
        let layout = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(12)
            .margin_top(8)
            .margin_bottom(8)
            .margin_start(8)
            .margin_end(8)
            .build();
        scroll.set_child(Some(&layout));
        let compact =
            adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 680sp").unwrap());
        compact.add_setters(&[(&layout, "orientation", gtk::Orientation::Vertical)]);

        let launch = adw::PreferencesGroup::new();
        let launch_column = gtk::Box::new(gtk::Orientation::Vertical, 6);
        launch_column.set_width_request(JOIN_WIDTH);
        launch_column.set_valign(gtk::Align::Start);
        let heading = gtk::Label::builder()
            .label("Join Place")
            .xalign(0.0)
            .css_classes(["heading"])
            .build();
        launch_column.append(&heading);
        let join = launch::JoinOptions::new(&launch, &window);
        let games = button("system-search-symbolic", "Games Selector");
        join.place.add_suffix(&games);
        launch_column.append(&game_name::label(&join.place, &join.private));
        launch_column.append(&launch);
        let launch_panel = adw::Clamp::builder()
            .maximum_size(JOIN_WIDTH)
            .tightening_threshold(JOIN_WIDTH)
            .hexpand(false)
            .child(&launch_column)
            .build();
        compact.add_setters(&[
            (&launch_panel, "maximum-size", 680i32),
            (&launch_panel, "tightening-threshold", 680i32),
        ]);
        window.add_breakpoint(compact);

        let profiles = adw::PreferencesGroup::builder()
            .title("Profiles")
            .hexpand(true)
            .vexpand(true)
            .build();
        let reload = button("view-refresh-symbolic", "Refresh profile photos");
        let profile_actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        profile_actions.append(&reload);
        profile_actions.append(&add);
        profiles.set_header_suffix(Some(&profile_actions));
        let search = gtk::SearchEntry::builder()
            .placeholder_text("Search profiles")
            .build();
        search.update_property(&[gtk::accessible::Property::Label("Search profiles")]);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
        list.set_vexpand(true);
        let rows = gtk::ListBox::new();
        let multi_select = db.multi_select().unwrap_or_else(|error| {
            Level::Error.log(error);
            true
        });
        rows.set_selection_mode(if multi_select {
            gtk::SelectionMode::Multiple
        } else {
            gtk::SelectionMode::Single
        });
        rows.add_css_class("boxed-list");
        rows.add_css_class("ram-profiles");
        rows.set_placeholder(Some(
            &adw::StatusPage::builder()
                .title("No matching profiles")
                .description("Try another group or search term.")
                .css_classes(["compact"])
                .build(),
        ));
        rows.set_filter_func(glib::clone!(
            #[weak]
            search,
            #[upgrade_or]
            true,
            move |row| {
                let query = search.text().trim().to_lowercase();
                row.downcast_ref::<adw::ActionRow>().is_some_and(|row| {
                    row.title().to_lowercase().contains(&query)
                        || row
                            .subtitle()
                            .is_some_and(|text| text.to_lowercase().contains(&query))
                })
            }
        ));
        search.connect_search_changed(glib::clone!(
            #[weak]
            rows,
            move |_| rows.invalidate_filter()
        ));
        let profile_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .min_content_height(200)
            .vexpand(true)
            .child(&rows)
            .css_classes(["card"])
            .build();
        search
            .bind_property("visible", &profile_scroll, "visible")
            .sync_create()
            .build();
        let group_bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let tabs = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .child(&group_bar)
            .build();
        list.append(&search);
        list.append(&tabs);
        list.append(&profile_scroll);
        profiles.add(&list);
        let empty = adw::StatusPage::builder()
            .title("Add your first profile")
            .description("Sign in through Nightcap to link a Roblox account.")
            .icon_name("avatar-default-symbolic")
            .css_classes(["compact"])
            .vexpand(true)
            .build();
        list.append(&empty);
        search
            .bind_property("visible", &reload, "visible")
            .sync_create()
            .build();
        layout.append(&profiles);
        layout.append(&launch_panel);
        let ui = Rc::new(Self {
            db,
            window,
            overlay,
            rows,
            row_ids: RefCell::new(Vec::new()),
            stop_buttons: Default::default(),
            launch_buttons: Default::default(),
            selection_anchor: Cell::new(None),
            group_bar,
            active_group: Cell::new(None),
            search,
            add,
            empty,
            join,
            photos: Default::default(),
            monitoring: Cell::new(false),
            sessions: Default::default(),
        });
        games.connect_clicked(glib::clone!(
            #[weak]
            ui,
            move |_| games::open(&ui)
        ));
        ui.bind_background_click(&scroll);
        ui.bind_actions(&settings, &reload);
        Level::Info.log("Application Started");
        Level::Info.log(format!("Current Version: {}", display_version()));
        match ui.runtime() {
            Ok(runtime) => {
                Level::Success.log(format!("Nightcap ready at {}", runtime.path.display()))
            }
            Err(_) => ui.notify(
                Level::Warning,
                "Choose a Nightcap executable in Settings → General.",
            ),
        }
        ui.refresh();
        let count = ui.row_ids.borrow().len();
        let noun = if count == 1 { "profile" } else { "profiles" };
        Level::Info.log(format!("Loaded {count} {noun}"));
        GtkWindowExt::set_focus(&ui.window, Some(&ui.add));
        ui.window.present();
        ui.optimize_storage();
        ui
    }

    fn bind_actions(self: &Rc<Self>, settings: &gtk::Button, reload: &gtk::Button) {
        let ui = self;
        self.rows.connect_selected_rows_changed(glib::clone!(
            #[weak]
            ui,
            move |_| ui.update_session_labels()
        ));
        self.search.connect_search_changed(glib::clone!(
            #[weak]
            ui,
            move |_| ui.update_session_labels()
        ));
        settings.connect_clicked(glib::clone!(
            #[weak]
            ui,
            move |_| ui.settings()
        ));
        reload.connect_clicked(glib::clone!(
            #[weak]
            ui,
            move |_| match ui.db.list() {
                Ok(profiles) => ui.sync_photos(&profiles, true),
                Err(error) => ui.error(&error.to_string()),
            }
        ));
        self.add.connect_clicked(glib::clone!(
            #[weak]
            ui,
            move |_| {
                if let Err(error) = ui.add_profile() {
                    ui.error(&error.to_string())
                }
            }
        ));
        self.window.connect_close_request(glib::clone!(
            #[weak]
            ui,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                if ui.sessions.borrow().is_empty() {
                    return glib::Propagation::Proceed;
                }
                ui.notify(
                    Level::Warning,
                    "Stop or close running sessions before quitting.",
                );
                glib::Propagation::Stop
            }
        ));
    }

    fn add_profile(self: &Rc<Self>) -> Result<()> {
        self.runtime()?;
        let id = self.db.pending(self.active_group.get())?;
        self.search.set_text("");
        self.toggle_session(id, None)
    }

    fn optimize_storage(&self) {
        let profiles = self.db.root.join("profiles");
        let hold = self.window.application().map(|app| app.hold());
        glib::spawn_future_local(async move {
            let _hold = hold;
            match gio::spawn_blocking(move || storage::optimize(&profiles)).await {
                Ok(Ok(_)) => (),
                Ok(Err(e)) => Level::Warning.log(format!("Storage optimization failed. {e:#}")),
                Err(_) => Level::Error.log("Storage worker failed."),
            }
        });
    }

    fn error(&self, msg: &str) {
        self.notify(Level::Error, msg);
    }

    fn notify(&self, level: Level, msg: &str) {
        level.log(msg);
        let toast = adw::Toast::new(msg);
        toast.set_use_markup(false);
        self.overlay.add_toast(toast);
    }

    fn runtime(&self) -> Result<Nightcap> {
        Nightcap::resolve(&self.db.runtime()?)
    }
}

pub fn run() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    let current_window = RefCell::new(None);
    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        match Store::open(glib::user_data_dir().join("evanovar-ram")) {
            Ok(db) => {
                current_window.replace(Some(Ui::build(app, db)));
            }
            Err(e) => {
                Level::Error.log(format!("Could not open profile database. {e:#}"));
                app.quit();
            }
        }
    });
    app.run()
}
