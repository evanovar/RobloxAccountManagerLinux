use super::*;

#[test]
fn scopes_keyring_to_one_profile() {
    let query = attributes(Path::new("/tmp/profiles/42")).unwrap();
    let (fields,) = query.get::<(HashMap<String, String>,)>().unwrap();
    assert_eq!(
        fields["profile"],
        "/tmp/profiles/42/data/mocktail/auth/roblox.cookie"
    );
    assert_eq!(fields["xdg:schema"], "space.bigrat.mocktail.Cookie");
}
