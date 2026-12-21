use super::Store;
use crate::roblox::games::Game;
use anyhow::Result;

impl Store {
    pub fn favorites(&self) -> Result<Vec<Game>> {
        let mut stmt = self.db.prepare(
            "SELECT place,server,title,universe FROM favorite_games ORDER BY rowid DESC",
        )?;
        Ok(stmt
            .query_map([], |row| {
                Ok(Game {
                    place: row.get(0)?,
                    server: row.get(1)?,
                    title: row.get(2)?,
                    universe: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn is_favorite(&self, game: &Game) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM favorite_games WHERE place=? AND server=?)",
            (game.place, &game.server),
            |row| row.get(0),
        )?)
    }

    pub fn save_favorite(&self, game: &Game) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO favorite_games(place,server,title,universe) VALUES(?,?,?,?)",
            (game.place, &game.server, &game.title, game.universe),
        )?;
        Ok(())
    }

    pub fn resolve_favorite(&self, place: i64, universe: i64, title: &str) -> Result<()> {
        self.db.execute(
            "UPDATE favorite_games SET universe=?,title=? WHERE place=?",
            (universe, title, place),
        )?;
        Ok(())
    }

    pub fn remove_favorite(&self, game: &Game) -> Result<()> {
        self.db.execute(
            "DELETE FROM favorite_games WHERE place=? AND server=?",
            (game.place, &game.server),
        )?;
        Ok(())
    }
}
