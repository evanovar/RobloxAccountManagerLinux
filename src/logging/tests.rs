use super::*;

#[test]
fn filters_sensitive_output_before_logging() {
    for message in [
        "roblox://experiences/start?placeId=42&linkCode=secret",
        "https://www.roblox.com/share?code=secret&type=Server",
        "privateServerLinkCode=secret",
        "accessCode=secret",
        ".ROBLOSECURITY=secret",
        "Authorization: Bearer secret",
    ] {
        assert!(!safe_message(message).contains("secret"));
    }
    assert_eq!(safe_message("Profile 2\nstarted."), "Profile 2 started.");
}
