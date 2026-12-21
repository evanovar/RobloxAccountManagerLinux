use super::*;

#[test]
fn place_and_home() -> Result<()> {
    assert_eq!(Destination::place(" ")?.uri()?, None);
    assert_eq!(
        Destination::place(" 123 ")?.uri()?,
        Some(format!("{PREFIX}placeId=123"))
    );
    for bad in ["0", "+9", "-1", "12&other", "18446744073709551616"] {
        assert!(Destination::place(bad).is_err());
    }
    Ok(())
}

#[test]
fn private_links_and_codes() -> Result<()> {
    let link = "https://www.roblox.com/games/123/example?foo=1&privateServerLinkCode=987";
    let expected = Some(format!("{PREFIX}placeId=123&linkCode=987"));
    assert_eq!(Destination::private("123", "987")?.uri()?, expected);
    assert_eq!(Destination::private("", link)?.uri()?, expected);
    assert_eq!(
        Destination::private("124", link)?.uri()?,
        Some(format!("{PREFIX}placeId=124&linkCode=987"))
    );
    assert!(Destination::private("", "987").is_err());
    for bad in [
        "https://example.org/games/123?privateServerLinkCode=987",
        "https://www.roblox.com/games/123?privateServerLinkCode=x&privateServerLinkCode=y",
        "https://www.roblox.com/games/123?privateServerLinkCode=x%26placeId=7",
        "https://www.roblox.com/share?code=123&type=Experience",
    ] {
        assert!(Destination::private("", bad).is_err());
    }

    assert!(matches!(
        Destination::private("", "https://www.roblox.com/share?type=Server&code=abc")?,
        Destination::Share(None, code) if code == "abc"
    ));
    let invite = serde_json::json!({"placeId": 123, "linkCode": 987});
    assert_eq!(share_query(&invite, None)?, "placeId=123&linkCode=987");
    assert_eq!(share_query(&invite, Some(124))?, "placeId=124&linkCode=987");
    let invite = serde_json::json!({"accessCode": "abc-def"});
    assert_eq!(
        share_query(&invite, Some(123))?,
        "placeId=123&accessCode=abc-def"
    );
    let invite = serde_json::json!({"placeId": "456", "linkCode": "789"});
    assert_eq!(share_query(&invite, None)?, "placeId=456&linkCode=789");
    Ok(())
}

#[test]
fn follow_by_user() -> Result<()> {
    assert_eq!(
        Destination::user(" 42 ")?.uri()?,
        Some(format!("{PREFIX}request=RequestFollowUser&userId=42"))
    );
    assert!(
        matches!(Destination::user("Example_User")?, Destination::Username(name) if name == "Example_User")
    );
    assert!(Destination::user("0").is_err());
    assert!(Destination::user("invalid&placeId=3").is_err());
    Ok(())
}

#[test]
fn log_destinations_exclude_invites() -> Result<()> {
    for code in [
        "private123",
        "01234567-89ab-cdef-0123-456789abcdef",
        "https://www.roblox.com/share?code=private123&type=Server",
    ] {
        assert_eq!(
            Destination::private("42", code)?.log_target(),
            "PlaceID: 42"
        );
    }
    assert_eq!(
        Destination::private(
            "",
            "https://www.roblox.com/share?code=private123&type=Server"
        )?
        .log_target(),
        "Resolving private server"
    );
    Ok(())
}
