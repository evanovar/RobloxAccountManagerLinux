use super::*;
use std::time::Duration;

fn descendant<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>) -> Option<T> {
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Ok(found) = widget.clone().downcast::<T>() {
            return Some(found);
        }
        if let Some(found) = descendant::<T>(&widget) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn has_label(root: &impl IsA<gtk::Widget>, text: &str) -> bool {
    let mut child = root.first_child();
    while let Some(widget) = child {
        if widget
            .downcast_ref::<gtk::Label>()
            .is_some_and(|label| label.text() == text)
            || has_label(&widget, text)
        {
            return true;
        }
        child = widget.next_sibling();
    }
    false
}

#[test]
#[ignore = "requires a GTK display"]
fn window_profile_lifecycle() -> Result<()> {
    crate::platform::configure_renderer();
    adw::init()?;
    let tmp = tempfile::tempdir()?;
    let db = Store::open(tmp.path().join("db"))?;
    let app = adw::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gio::Cancellable>)?;
    let ui = Ui::build(&app, db);
    assert!(gtk::IconTheme::for_display(&gtk::gdk::Display::default().unwrap()).has_icon(APP_ID));
    assert!(ui.empty.is_visible());
    ui.db.save(None, "<Player>", "a & b")?;
    ui.refresh();
    let row = ui
        .rows
        .row_at_index(0)
        .unwrap()
        .downcast::<adw::ActionRow>()
        .unwrap();
    assert_eq!(row.title(), "<Player>");
    assert!(!ui.empty.is_visible());
    for (query, visible) in [
        ("unmatched", false),
        ("PLAYER", true),
        ("a & b", true),
        ("", true),
    ] {
        ui.search.set_text(query);
        ui.search.emit_by_name::<()>("search-changed", &[]);
        assert_eq!(row.is_child_visible(), visible);
    }
    row.activate_action("profile.edit", None)?;
    let edit = ui
        .window
        .visible_dialog()
        .unwrap()
        .downcast::<adw::AlertDialog>()
        .unwrap();
    assert_eq!(edit.heading().as_deref(), Some("Edit profile"));
    assert!(!edit.has_response("remove"));
    edit.force_close();
    drop(edit);
    row.activate_action("profile.remove", None)?;
    let confirm = ui
        .window
        .visible_dialog()
        .unwrap()
        .downcast::<adw::AlertDialog>()
        .unwrap();
    assert_eq!(confirm.heading().as_deref(), Some("Remove profile?"));
    confirm.force_close();
    drop(confirm);
    let first_id = ui.db.list()?[0].id;
    let group = ui.db.save_group(None, "Main")?;
    let hidden = ui.db.pending(None)?;
    let last = ui.db.pending(None)?;
    ui.refresh();
    let first = ui.rows.row_at_index(0).unwrap();
    let middle = ui.rows.row_at_index(1).unwrap();
    let end = ui.rows.row_at_index(2).unwrap();
    let plain = gtk::gdk::ModifierType::empty();
    ui.select_profile(&first, plain);
    ui.select_profile(&end, gtk::gdk::ModifierType::CONTROL_MASK);
    assert_eq!(ui.selected_ids(), [first_id, last]);
    ui.select_profile(&end, plain);
    assert_eq!(ui.selected_ids(), [first_id]);
    ui.select_profile(&end, gtk::gdk::ModifierType::SHIFT_MASK);
    assert_eq!(ui.selected_ids(), [first_id, hidden, last]);
    ui.select_profile(&middle, plain);
    assert_eq!(ui.selected_ids(), [first_id, last]);
    let start = std::time::Instant::now();
    while end.height() == 0 || ui.window.visible_dialog().is_some() {
        assert!(start.elapsed() < Duration::from_secs(3));
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    let scroll = ui
        .rows
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap();
    let content = scroll
        .parent()
        .unwrap()
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap();
    let click = content
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(|controller| controller.ok()?.downcast::<gtk::GestureClick>().ok())
        .find(|click| click.name().as_deref() == Some("clear-profile-selection"))
        .unwrap();
    let press = |widget: &gtk::Widget, y: f32| {
        let point = widget
            .compute_point(&content, &gtk::graphene::Point::new(20., y))
            .unwrap();
        click.emit_by_name::<()>(
            "pressed",
            &[&1i32, &f64::from(point.x()), &f64::from(point.y())],
        );
    };
    press(first.upcast_ref(), 15.);
    press(ui.join.place.upcast_ref(), 15.);
    press(ui.add.upcast_ref(), 15.);
    assert_eq!(ui.selected_ids(), [first_id, last]);
    press(&scroll, scroll.height() as f32 - 10.);
    assert!(ui.selected_ids().is_empty());
    assert_eq!(ui.selection_anchor.get(), None);
    ui.select_profile(&first, plain);
    ui.select_profile(&end, gtk::gdk::ModifierType::CONTROL_MASK);
    first.activate_action(&format!("profile.group-{group}"), None)?;
    ui.rows.unselect_all();
    let tab = ui
        .group_bar
        .first_child()
        .unwrap()
        .next_sibling()
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    tab.emit_clicked();
    assert_eq!(*ui.row_ids.borrow(), [first_id, last]);
    let drop_before_first = |id: i64| {
        let drop_row = ui.rows.row_at_index(0).unwrap();
        let target = drop_row
            .observe_controllers()
            .iter::<glib::Object>()
            .find_map(|item| item.ok()?.downcast::<gtk::DropTarget>().ok())
            .unwrap();
        let source = glib::BoxedValue(id.to_value());
        assert!(target.emit_by_name::<bool>("drop", &[&source, &0f64, &0f64]));
    };
    drop_before_first(last);
    assert_eq!(*ui.row_ids.borrow(), [last, first_id]);
    ui.group_bar
        .first_child()
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert_eq!(*ui.row_ids.borrow(), [last, hidden, first_id]);
    drop_before_first(first_id);
    assert_eq!(*ui.row_ids.borrow(), [first_id, last, hidden]);
    ui.db.delete_group(group)?;
    for id in [first_id, hidden, last] {
        ui.db.remove(id, |_| Ok(()))?;
    }
    ui.refresh();
    assert!(ui.empty.is_visible());
    let fake = tmp.path().join("nightcap.AppImage");
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(
        &fake,
        r#"#!/bin/sh
if [ "${1:-}" = "--help" ]; then exit; fi
printf '%s' "${GSK_RENDERER-unset}" > renderer
if [ "${MOCKTAIL_NATIVE_LOGIN:-}" = 0 ]; then
  echo '  [auth] typed Roblox identity resolved for production VM'
  echo '  [engine] NativeSettings userId=444'
else
  printf '%s' "$2" > joined
  if [ "$2" = 'roblox://experiences/start?placeId=999' ]; then exit 0; fi
  if [ "$2" = 'roblox://experiences/start?placeId=123' ]; then
    echo '  [auth] typed Roblox identity resolved for production VM'
    echo '  [engine] NativeSettings userId=444'
  fi
fi
exec sleep 8
"#,
    )?;
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700))?;
    ui.db.set_runtime(fake.to_str().unwrap())?;
    let id = ui.db.pending(None)?;
    ui.refresh();
    for entry in [&ui.join.place, &ui.join.private] {
        let keys = entry
            .observe_controllers()
            .iter::<glib::Object>()
            .filter_map(|item| item.ok()?.downcast::<gtk::EventControllerKey>().ok())
            .find(|controller| controller.propagation_phase() == gtk::PropagationPhase::Capture)
            .unwrap();
        let press = |key: gtk::gdk::Key| {
            keys.emit_by_name::<bool>(
                "key-pressed",
                &[&key, &0u32, &gtk::gdk::ModifierType::empty()],
            )
        };
        entry.grab_focus();
        entry.set_text("123");
        entry.set_position(0);
        assert!(press(gtk::gdk::Key::BackSpace));
        assert!(press(gtk::gdk::Key::Return));
        assert!(GtkWindowExt::focus(&ui.window).is_none());
        assert_eq!(entry.text(), "123");
        entry.grab_focus();
        entry.set_text("456");
        assert!(press(gtk::gdk::Key::Escape));
        assert_eq!(entry.text(), "123");
        entry.grab_focus();
        for controller in ui.window.observe_controllers().iter::<glib::Object>() {
            if let Ok(click) = controller?.downcast::<gtk::GestureClick>()
                && click.propagation_phase() == gtk::PropagationPhase::Capture
            {
                click.emit_by_name::<()>("pressed", &[&1i32, &1.0f64, &1.0f64]);
            }
        }
        assert!(GtkWindowExt::focus(&ui.window).is_none());
        entry.set_text("");
    }
    ui.join.place.set_text("123");
    ui.toggle_session(id, None)?;
    let wait_for = |done: &dyn Fn() -> bool| {
        let start = std::time::Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(5));
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait_for(&|| ui.sessions.borrow().is_empty());
    assert_eq!(ui.db.list()?[0].user_id, Some(444));
    let second = ui.db.pending(None)?;
    ui.db.link(second, 555)?;
    ui.toggle_session(id, Some(444))?;
    ui.join.place.set_text("");
    ui.join
        .private
        .set_text("https://www.roblox.com/games/123/example?privateServerLinkCode=987");
    ui.toggle_session(second, Some(555))?;
    assert!(ui.join.place.text().is_empty());
    let joined = ui.db.directory(id).join("joined");
    wait_for(&|| {
        [id, second].iter().all(|profile| {
            ui.db.directory(*profile).join("joined").exists()
                && matches!(
                    ui.sessions.borrow().get(profile),
                    Some(Session::Running(..))
                )
        })
    });
    assert_eq!(
        std::fs::read_to_string(joined)?,
        "roblox://experiences/start?placeId=123"
    );
    assert_eq!(
        std::fs::read_to_string(ui.db.directory(second).join("joined"))?,
        "roblox://experiences/start?placeId=123&linkCode=987"
    );
    if let Ok(expected) = std::env::var("RAM_TEST_EXPECT_RENDERER") {
        assert_eq!(
            std::fs::read_to_string(ui.db.directory(id).join("renderer"))?,
            expected
        );
    }
    ui.settings();
    let dialog = ui.window.visible_dialog().unwrap();
    let version = format!("Version: {}", display_version());
    assert!(has_label(&dialog, &version));
    let stack = descendant::<adw::ViewStack>(&dialog).unwrap();
    assert_eq!(stack.visible_child_name().as_deref(), Some("general"));
    let multi = descendant::<adw::SwitchRow>(&stack).unwrap();
    assert!(multi.is_active());
    multi.set_active(false);
    assert!(!ui.db.multi_select()?);
    ui.select_profile(&ui.rows.row_at_index(0).unwrap(), plain);
    ui.select_profile(
        &ui.rows.row_at_index(1).unwrap(),
        gtk::gdk::ModifierType::CONTROL_MASK,
    );
    assert_eq!(ui.selected_ids(), [second]);
    ui.select_profile(
        &ui.rows.row_at_index(0).unwrap(),
        gtk::gdk::ModifierType::SHIFT_MASK,
    );
    assert_eq!(ui.selected_ids(), [id]);
    multi.set_active(true);
    assert!(ui.db.multi_select()?);
    assert_eq!(ui.db.runtime()?, fake.to_str().unwrap());
    stack.set_visible_child_name("console");
    let console = descendant::<gtk::TextView>(&stack).unwrap();
    let buffer = console.buffer();
    let output = || buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    wait_for(&|| output().contains("[INFO] Application Started"));
    assert!(output().contains(&format!("[INFO] Current Version: {}", display_version())));
    assert!(!output().contains("Multi Select"));
    for level in [Level::Info, Level::Warning, Level::Error, Level::Success] {
        level.log("test message");
    }
    wait_for(&|| output().contains("[SUCCESS] test message"));
    for level in [Level::Info, Level::Warning, Level::Error, Level::Success] {
        let tag = buffer.tag_table().lookup(level.label()).unwrap();
        let (begin, end) = buffer
            .start_iter()
            .forward_search(level.label(), gtk::TextSearchFlags::empty(), None)
            .unwrap();
        assert!(begin.has_tag(&tag));
        assert!(end.tags().is_empty());
    }
    assert!(output().contains("[INFO] PlaceID: 123"));
    assert!(!output().contains("confirmed Roblox user"));
    assert!(!output().contains("(PID "));
    assert!(!output().contains("linkCode=987"));
    assert!(!output().contains("privateServerLinkCode"));
    assert!(!output().contains("roblox://"));
    let bar = stack
        .child_by_name("console")
        .unwrap()
        .first_child()
        .unwrap();
    let clear = bar.last_child().unwrap().downcast::<gtk::Button>().unwrap();
    clear.emit_clicked();
    assert!(output().is_empty());
    assert!(crate::logging::since(0).is_empty());
    Level::Info.log("New output");
    wait_for(&|| output().contains("[INFO] New output"));
    assert!(!output().contains("test message"));
    let text = output();
    let timestamp = buffer.tag_table().lookup("timestamp").unwrap();
    assert!(buffer.start_iter().has_tag(&timestamp));
    assert!(buffer.iter_at_offset(10).tags().is_empty());
    assert!(text.starts_with('['));
    assert_eq!(&text[10..], " [INFO] New output\n");
    let time = text[1..9]
        .split(':')
        .map(str::parse::<u8>)
        .collect::<Result<Vec<_>, _>>()?;
    assert!(matches!(time.as_slice(), [0..=23, 0..=59, 0..=59]));
    dialog.force_close();
    ui.toggle_session(id, Some(444))?;
    wait_for(&|| ui.sessions.borrow().len() == 1);
    assert!(ui.sessions.borrow().contains_key(&second));
    ui.toggle_session(second, Some(555))?;
    wait_for(&|| ui.sessions.borrow().is_empty());
    assert!(!ui.monitoring.get());
    ui.join.place.set_text("");
    ui.join.private.set_text("");
    assert!(ui.join.destination()?.uri()?.is_none());
    let profile = &ui.db.list()?[0];
    let row = ui.rows.row_at_index(0).unwrap();
    row.activate_action("profile.user", None)?;
    let prompt = ui
        .window
        .visible_dialog()
        .unwrap()
        .downcast::<adw::AlertDialog>()
        .unwrap();
    assert_eq!(prompt.heading().as_deref(), Some("Join User"));
    prompt.force_close();
    ui.join.place.set_text("invalid");
    ui.join.private.set_text("invalid");
    let before = crate::logging::since(0).last().unwrap().id;
    row.activate_action("profile.home", None)?;
    let launched = ui.db.directory(profile.id).join("joined");
    wait_for(&|| {
        matches!(
            ui.sessions.borrow().get(&profile.id),
            Some(Session::Running(..))
        ) && std::fs::read_to_string(&launched).is_ok_and(|uri| uri.is_empty())
    });
    assert_eq!(ui.join.place.text(), "invalid");
    assert_eq!(ui.join.private.text(), "invalid");
    ui.toggle_session(profile.id, profile.user_id)?;
    wait_for(&|| ui.sessions.borrow().is_empty());
    let logs = crate::logging::since(before);
    let home_profile = profile.id;
    assert_eq!(logs.len(), 4);
    assert_eq!(
        logs[0].message,
        format!("Launching profile {home_profile}..")
    );
    assert_eq!(logs[1].message, "PlaceID: roblox_home");
    assert_eq!(logs[2].level, Level::Success);
    assert_eq!(
        logs[2].message,
        format!("Profile {home_profile} successfully started")
    );
    assert!(
        logs[3]
            .message
            .starts_with(&format!("Profile {home_profile} stopped with "))
    );
    ui.join.private.set_text("");
    ui.join.place.set_text("999");
    ui.toggle_session(id, Some(444))?;
    wait_for(&|| ui.sessions.borrow().is_empty());
    assert!(
        crate::logging::since(before)
            .iter()
            .any(|line| line.level == Level::Info
                && line.message == format!("Profile {id} stopped with exit status: 0"))
    );
    ui.join.place.set_text("123");
    ui.toggle_session(second, Some(555))?;
    wait_for(&|| ui.sessions.borrow().is_empty());
    assert!(
        crate::logging::since(before)
            .iter()
            .any(|line| line.level == Level::Error
                && line.message.contains("reported a different Roblox account"))
    );
    let group = ui.db.save_group(None, "Launch test")?;
    let third = ui.db.pending(Some(group))?;
    ui.db.link(third, 666)?;
    let unlinked = ui.db.pending(Some(group))?;
    ui.db.set_membership(&[second], group, true)?;
    ui.refresh();
    ui.join.place.set_text("456");
    ui.join.private.set_text("");
    let first = ui.rows.row_at_index(0).unwrap();
    let other = ui.rows.row_at_index(1).unwrap();
    ui.select_profile(&first, plain);
    ui.select_profile(&other, gtk::gdk::ModifierType::CONTROL_MASK);
    let launch = ui.launch_buttons.borrow()[&id].clone();
    assert_eq!(launch.label().as_deref(), Some("Launch 2 profiles"));
    assert_eq!(
        ui.launch_buttons.borrow()[&third].label().as_deref(),
        Some("Launch")
    );
    ui.select_profile(&other, plain);
    assert_eq!(launch.label().as_deref(), Some("Launch"));
    ui.select_profile(&other, gtk::gdk::ModifierType::CONTROL_MASK);
    launch.emit_by_name::<()>("clicked", &[]);
    assert_eq!(ui.sessions.borrow().len(), 2);
    ui.join.place.set_text("789");
    ui.launch_group(group)?;
    assert_eq!(ui.sessions.borrow().len(), 3);
    assert!(!ui.sessions.borrow().contains_key(&unlinked));
    assert!(ui.launch_group(group).is_err());
    wait_for(&|| {
        [id, second, third].iter().all(|&profile| {
            let place = if profile == third { 789 } else { 456 };
            std::fs::read_to_string(ui.db.directory(profile).join("joined"))
                .is_ok_and(|uri| uri == format!("roblox://experiences/start?placeId={place}"))
                && matches!(
                    ui.sessions.borrow().get(&profile),
                    Some(Session::Running(..))
                )
        })
    });
    let logs = crate::logging::since(0);
    assert!(
        logs.iter()
            .any(|line| line.message.contains("2 started, 0 failed"))
    );
    assert!(logs.iter().any(|line| {
        line.message
            .contains(&format!("Skipped profile {unlinked}. Sign in first."))
    }));
    let stop = ui.stop_buttons.borrow()[&id].clone();
    assert_eq!(stop.label().as_deref(), Some("Stop 2 profiles"));
    assert_eq!(
        ui.stop_buttons.borrow()[&third].label().as_deref(),
        Some("Stop")
    );
    let other = ui.rows.row_at_index(1).unwrap();
    ui.select_profile(&other, plain);
    assert_eq!(stop.label().as_deref(), Some("Stop"));
    ui.select_profile(&other, gtk::gdk::ModifierType::CONTROL_MASK);
    stop.emit_clicked();
    wait_for(&|| ui.sessions.borrow().len() == 1);
    assert!(ui.sessions.borrow().contains_key(&third));
    ui.launch_profiles(&[id, second], crate::nightcap::Destination::Home)?;
    wait_for(&|| ui.stop_buttons.borrow().len() == 3);
    ui.active_group.set(Some(group));
    ui.refresh();
    ui.group_bar
        .observe_children()
        .iter::<glib::Object>()
        .find_map(|child| child.ok()?.downcast::<gtk::MenuButton>().ok())
        .unwrap()
        .activate_action("group.stop", None)?;
    wait_for(&|| ui.sessions.borrow().len() == 1);
    assert!(ui.sessions.borrow().contains_key(&id));
    assert!(ui.stop_group(group).is_err());
    ui.toggle_session(id, Some(444))?;
    wait_for(&|| ui.sessions.borrow().is_empty());
    ui.window.close();
    let weak = Rc::downgrade(&ui);
    drop(ui);
    assert!(weak.upgrade().is_none());
    Ok(())
}

#[test]
#[ignore = "requires a GTK display and the public Roblox games API"]
fn game_name_preview() {
    adw::init().unwrap();
    let place = adw::EntryRow::new();
    let private = adw::EntryRow::new();
    let label = game_name::label(&place, &private);
    assert_eq!(label.label(), "Current: Roblox Home");
    place.set_text("123");
    place.set_text("4924922222");
    let start = std::time::Instant::now();
    while label.label() == "Current: Loading…" {
        assert!(start.elapsed() < Duration::from_secs(20));
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(10));
    }
    eprintln!("{}", label.label());
    assert!(label.label().contains("Brookhaven"));
    assert_eq!(label.ellipsize(), gtk::pango::EllipsizeMode::End);
    place.set_text("");
    assert_eq!(label.label(), "Current: Roblox Home");
}

#[test]
#[ignore = "requires a GTK display, isolated cache and session bus"]
fn remove_local_profile() -> Result<()> {
    let sandbox = std::path::PathBuf::from(std::env::var("RAM_REMOVAL_TEST_DIR")?);
    assert_eq!(glib::user_cache_dir(), sandbox.join("cache"));
    let tmp = tempfile::tempdir_in(&sandbox)?;
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    let deleted = mock_keyring(&bus)?;
    crate::platform::configure_renderer();
    adw::init()?;
    let db = Store::open(tmp.path().join("db"))?;
    let id = db.pending(None)?;
    db.link(id, 123)?;
    let directory = db.directory(id);
    std::fs::create_dir_all(&directory)?;
    std::fs::write(directory.join("test"), "temporary profile")?;
    let cache = glib::user_cache_dir().join("evanovar-ram/avatars");
    std::fs::create_dir_all(&cache)?;
    std::fs::write(cache.join("123.png"), "test")?;
    let app = adw::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gio::Cancellable>)?;
    let ui = Ui::build(&app, db);
    ui.rows
        .row_at_index(0)
        .unwrap()
        .activate_action("profile.remove", None)?;
    let alert = ui
        .window
        .visible_dialog()
        .unwrap()
        .downcast::<adw::AlertDialog>()
        .unwrap();
    assert!(alert.body().contains("Roblox 123"));
    alert.emit_by_name_with_details::<()>(
        "response",
        glib::Quark::from_str("remove"),
        &[&"remove"],
    );
    alert.force_close();
    assert!(matches!(
        ui.sessions.borrow().get(&id),
        Some(Session::Removing)
    ));
    let start = std::time::Instant::now();
    while !ui.sessions.borrow().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(12));
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(ui.db.list()?.is_empty());
    assert!(!directory.exists());
    assert!(!cache.join("123.png").exists());
    assert!(deleted.get());
    ui.window.close();
    Ok(())
}

fn mock_keyring(bus: &gio::DBusConnection) -> Result<Rc<Cell<bool>>> {
    use glib::variant::ObjectPath;
    let schema = gio::DBusNodeInfo::for_xml(
        r#"<node>
        <interface name="org.freedesktop.Secret.Service">
            <method name="SearchItems">
                <arg type="a{ss}" direction="in"/>
                <arg type="ao" direction="out"/>
                <arg type="ao" direction="out"/>
            </method>
        </interface>
        <interface name="org.freedesktop.Secret.Item">
            <method name="Delete"><arg type="o" direction="out"/></method>
        </interface>
    </node>"#,
    )?;
    let service = schema
        .lookup_interface("org.freedesktop.Secret.Service")
        .unwrap();
    let item = schema
        .lookup_interface("org.freedesktop.Secret.Item")
        .unwrap();
    let deleted = Rc::new(Cell::new(false));
    let flag = deleted.clone();
    bus.register_object("/org/freedesktop/secrets", &service)
        .method_call(|_, _, _, _, _, _, call| {
            let result = (
                vec![ObjectPath::try_from("/test/item").unwrap()],
                Vec::<ObjectPath>::new(),
            );
            call.return_value(Some(&result.to_variant()));
        })
        .build()?;
    bus.register_object("/test/item", &item)
        .method_call(move |_, _, _, _, _, _, call| {
            flag.set(true);
            call.return_value(Some(&(ObjectPath::try_from("/").unwrap(),).to_variant()));
        })
        .build()?;
    Ok(deleted)
}
