use super::*;

#[test]
#[ignore = "requires a GTK display and public Roblox game data"]
fn game_selector() -> anyhow::Result<()> {
    use std::time::Instant;
    crate::platform::configure_renderer();
    adw::init()?;
    let tmp = tempfile::tempdir()?;
    let db = crate::storage::Store::open(tmp.path().join("db"))?;
    let app = adw::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gio::Cancellable>)?;
    let ui = Ui::build(&app, db);
    let picker = present(&ui);
    let wait = |ready: &dyn Fn() -> bool| {
        let start = Instant::now();
        while !ready() {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "{}",
                picker.status.text()
            );
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait(&|| !picker.visible.borrow().is_empty());
    let first = picker.grid.child_at_index(0).unwrap();
    let image = first
        .child()
        .unwrap()
        .first_child()
        .unwrap()
        .downcast::<gtk::Image>()
        .unwrap();
    wait(&|| image.paintable().is_some());
    if picker.next.is_sensitive() {
        picker.next.emit_clicked();
        assert_eq!(picker.index.get(), 1);
        picker.previous.emit_clicked();
    }
    picker.search.set_text("Brookhaven");
    wait(&|| {
        picker
            .visible
            .borrow()
            .iter()
            .any(|g| g.place == 4924922222)
    });
    picker.list.set_active(true);
    picker
        .grid
        .select_child(&picker.grid.child_at_index(0).unwrap());
    let game = picker.selected().unwrap();
    let star = || picker.favorite.icon_name().unwrap();
    assert_eq!(star(), "non-starred-symbolic");
    picker.favorite.emit_clicked();
    assert_eq!(star(), "starred-symbolic");
    assert!(ui.db.is_favorite(&game)?);
    picker.grid.unselect_all();
    picker
        .grid
        .select_child(&picker.grid.child_at_index(0).unwrap());
    assert_eq!(star(), "starred-symbolic");
    picker.favorite.emit_clicked();
    assert_eq!(star(), "non-starred-symbolic");
    assert!(!ui.db.is_favorite(&game)?);
    picker.favorite.emit_clicked();
    picker.saved.set_active(true);
    assert_eq!(picker.visible.borrow().len(), 1);
    picker
        .grid
        .select_child(&picker.grid.child_at_index(0).unwrap());
    picker.favorite.emit_clicked();
    assert!(ui.db.favorites()?.is_empty());
    assert_eq!(star(), "non-starred-symbolic");
    picker.saved.set_active(false);
    ui.join.private.set_text("oldcode");
    picker
        .grid
        .select_child(&picker.grid.child_at_index(0).unwrap());
    picker.apply.emit_clicked();
    assert_eq!(ui.join.place.text(), game.place.to_string());
    assert!(ui.join.private.text().is_empty());
    wait(&|| ui.window.visible_dialog().is_none());
    let saved = present(&ui);
    saved.saved.set_active(true);
    ui.join.private.set_text("private123");
    saved.add_dialog();
    let form = ui
        .window
        .visible_dialog()
        .unwrap()
        .downcast::<adw::AlertDialog>()
        .unwrap();
    assert!(form.is_response_enabled("add"));
    form.emit_by_name_with_details::<()>("response", glib::Quark::from_str("add"), &[&"add"]);
    form.force_close();
    assert_eq!(ui.db.favorites()?[0].server, "private123");
    ui.join.private.set_text("");
    saved.apply(0);
    assert_eq!(ui.join.private.text(), "private123");
    let logs = crate::logging::since(0);
    assert!(
        logs.iter()
            .any(|line| line.message.contains("Selected private server at place"))
    );
    assert!(logs.iter().all(|line| !line.message.contains("private123")));
    ui.window.close();
    Ok(())
}
