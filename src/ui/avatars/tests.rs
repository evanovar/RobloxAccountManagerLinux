use super::*;

#[test]
#[ignore = "requires a GTK display and live Roblox thumbnails"]
fn render_headshots() {
    adw::init().unwrap();
    let profiles = [Profile {
        id: 1,
        name: "Roblox".into(),
        notes: String::new(),
        user_id: Some(1),
    }];
    let mut photos = Avatars::default();
    photos.sync(&profiles, true, &HashMap::new());
    let row = adw::ActionRow::new();
    row.add_prefix(&photos.widget(&profiles[0]));
    let avatar = photos.widget(&profiles[0]);
    let start = std::time::Instant::now();
    while avatar.custom_image().is_none() || !cache_path(1).exists() {
        assert!(start.elapsed() < Duration::from_secs(22));
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(15));
    }
    let mut cached = Avatars::default();
    cached.sync(&profiles, false, &HashMap::new());
    assert!(cached.widget(&profiles[0]).custom_image().is_some());
}
