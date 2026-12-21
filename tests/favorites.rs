mod common;
use anyhow::Result;
use evanovar_ram::roblox::games::Game;
#[test]
fn keeps_distinct_private_servers() -> Result<()> {
    let (_tmp, db) = common::temporary_store()?;
    let mut game = Game {
        place: 12,
        server: String::new(),
        title: "Test".into(),
        universe: None,
    };
    assert!(!db.is_favorite(&game)?);
    db.save_favorite(&game)?;
    assert!(db.is_favorite(&game)?);
    game.server = "abc".into();
    assert!(!db.is_favorite(&game)?);
    db.save_favorite(&game)?;
    db.save_favorite(&game)?;
    db.resolve_favorite(12, 34, "Updated")?;
    assert_eq!(db.favorites()?.len(), 2);
    db.remove_favorite(&game)?;
    assert!(!db.is_favorite(&game)?);
    let saved = db.favorites()?;
    assert_eq!(saved.len(), 1);
    assert!(saved[0].server.is_empty());
    assert_eq!(saved[0].title, "Updated");
    Ok(())
}
