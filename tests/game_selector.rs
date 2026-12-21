mod common;

use anyhow::{Context, Result};
use evanovar_ram::{nightcap::Destination, roblox::games, storage::Store};

#[test]
#[ignore = "requires public Roblox game search"]
fn save_and_reopen_search_result() -> Result<()> {
    let (_tmp, db) = common::temporary_store()?;
    let session = adw::glib::uuid_string_random();
    let pages = games::browse("Brookhaven", &session, "").map_err(anyhow::Error::msg)?;
    let game = pages
        .iter()
        .flat_map(|page| &page.games)
        .find(|game| game.place == 4924922222)
        .context("Brookhaven missing from results")?;
    db.save_favorite(game)?;
    let path = db.root.clone();
    drop(db);
    let db = Store::open(path)?;
    let saved = db.favorites()?.pop().context("Missing favorite")?;
    assert_eq!(saved.title, game.title);
    assert_eq!(saved.universe, game.universe);
    assert!(saved.server.is_empty());
    let destination = Destination::place(&saved.place.to_string())?;
    assert!(matches!(destination,Destination::Place(id) if id==game.place));
    Ok(())
}
