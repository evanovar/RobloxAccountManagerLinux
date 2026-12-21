use super::{Level, Ui, button, console};
use crate::nightcap::Nightcap;
use adw::{glib, gtk, prelude::*};
use anyhow::Context;
use std::rc::Rc;

impl Ui {
    pub(super) fn settings(self: &Rc<Self>) {
        let dialog = adw::Dialog::builder()
            .title("Settings")
            .content_width(560)
            .content_height(360)
            .build();
        let overlay = adw::ToastOverlay::new();
        let stack = adw::ViewStack::new();
        let general = self.general_settings(&overlay);
        stack.add_titled_with_icon(
            &general,
            Some("general"),
            "General",
            "emblem-system-symbolic",
        );
        stack.add_titled_with_icon(
            &console::page(),
            Some("console"),
            "Console",
            "utilities-terminal-symbolic",
        );
        let tabs = adw::ViewSwitcher::builder()
            .stack(&stack)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .build();
        let header = adw::HeaderBar::builder().title_widget(&tabs).build();
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        let version = gtk::Label::builder()
            .label(format!("Version: {}", super::display_version()))
            .css_classes(["caption", "dim-label"])
            .margin_top(4)
            .margin_bottom(6)
            .selectable(true)
            .build();
        view.add_bottom_bar(&version);
        view.set_bottom_bar_style(adw::ToolbarStyle::Flat);
        overlay.set_child(Some(&stack));
        view.set_content(Some(&overlay));
        dialog.set_child(Some(&view));
        dialog.present(Some(&self.window));
    }

    fn general_settings(self: &Rc<Self>, overlay: &adw::ToastOverlay) -> adw::PreferencesPage {
        let page = adw::PreferencesPage::new();
        let profiles = adw::PreferencesGroup::builder().title("Profiles").build();
        let multi = adw::SwitchRow::builder()
            .title("Multi Select")
            .subtitle("Ctrl-click individual profiles or Shift-click a range.")
            .active(self.rows.selection_mode() == gtk::SelectionMode::Multiple)
            .build();
        profiles.add(&multi);
        page.add(&profiles);
        let ui = self;
        multi.connect_active_notify(glib::clone!(
            #[weak]
            ui,
            #[weak]
            overlay,
            move |row| {
                let enabled = row.is_active();
                if enabled == (ui.rows.selection_mode() == gtk::SelectionMode::Multiple) {
                    return;
                }
                if let Err(error) = ui.db.set_multi_select(enabled) {
                    row.set_active(!enabled);
                    show_error(&overlay, error);
                    return;
                }
                ui.rows.unselect_all();
                ui.selection_anchor.set(None);
                ui.rows.set_selection_mode(if enabled {
                    gtk::SelectionMode::Multiple
                } else {
                    gtk::SelectionMode::Single
                });
            }
        ));
        let nightcap = adw::PreferencesGroup::builder()
            .title("Nightcap")
            .description("Nightcap executable")
            .build();
        let executable = adw::ActionRow::builder()
            .title("Executable")
            .use_markup(false)
            .subtitle_lines(1)
            .build();
        let choose = button("folder-open-symbolic", "Choose Nightcap executable");
        executable.add_suffix(&choose);
        executable.set_activatable_widget(Some(&choose));
        let reset = gtk::Button::builder()
            .label("Detect automatically")
            .valign(gtk::Align::Center)
            .build();
        let auto = adw::ActionRow::builder()
            .title("Use system installation")
            .build();
        auto.add_suffix(&reset);
        auto.set_activatable_widget(Some(&reset));
        nightcap.add(&executable);
        nightcap.add(&auto);
        page.add(&nightcap);
        self.runtime_label(&executable, &auto);
        reset.connect_clicked(glib::clone!(
            #[weak]
            ui,
            #[weak]
            executable,
            #[weak]
            auto,
            #[weak]
            overlay,
            move |_| {
                ui.save_runtime("", &executable, &auto, &overlay);
            }
        ));
        choose.connect_clicked(glib::clone!(
            #[weak]
            ui,
            #[weak]
            executable,
            #[weak]
            auto,
            #[weak]
            overlay,
            move |_| {
                let chooser = gtk::FileChooserNative::new(
                    Some("Select Nightcap AppImage or mocktail"),
                    Some(&ui.window),
                    gtk::FileChooserAction::Open,
                    Some("Select"),
                    Some("Cancel"),
                );
                glib::spawn_future_local(async move {
                    if chooser.run_future().await == gtk::ResponseType::Accept {
                        let file = chooser.file().and_then(|file| file.path());
                        let path = file
                            .as_deref()
                            .and_then(|path| path.to_str())
                            .context("Choose a local executable with a UTF-8 path.");
                        match path {
                            Ok(path) => ui.save_runtime(path, &executable, &auto, &overlay),
                            Err(error) => show_error(&overlay, error),
                        }
                    }
                    chooser.destroy();
                });
            }
        ));
        page
    }

    fn runtime_label(&self, executable: &adw::ActionRow, auto: &adw::ActionRow) {
        let path = self.db.runtime().unwrap_or_default();
        auto.set_visible(!path.is_empty());
        executable.set_title(if path.is_empty() {
            "Executable (automatic)"
        } else {
            "Executable"
        });
        let label = match Nightcap::resolve(&path) {
            Ok(runtime) => runtime.path.display().to_string(),
            Err(_) if path.is_empty() => "Choose an AppImage or the mocktail executable".into(),
            Err(_) => format!("Unavailable  {path}"),
        };
        executable.set_subtitle(&label);
        executable.set_tooltip_text(Some(&label));
    }

    fn save_runtime(
        &self,
        path: &str,
        executable: &adw::ActionRow,
        auto: &adw::ActionRow,
        overlay: &adw::ToastOverlay,
    ) {
        match Nightcap::resolve(path).and_then(|runtime| {
            self.db.set_runtime(path)?;
            Ok(runtime)
        }) {
            Ok(runtime) => {
                self.runtime_label(executable, auto);
                Level::Success.log(format!(
                    "Nightcap executable set to {}",
                    runtime.path.display()
                ));
            }
            Err(error) => show_error(overlay, error),
        }
    }
}

fn show_error(overlay: &adw::ToastOverlay, error: anyhow::Error) {
    Level::Error.log(&error);
    let toast = adw::Toast::new(&error.to_string());
    toast.set_use_markup(false);
    overlay.add_toast(toast);
}
