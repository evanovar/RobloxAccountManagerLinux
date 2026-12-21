use super::Store;
use anyhow::{Result, ensure};
use std::collections::HashSet;

impl Store {
    pub fn groups(&self) -> Result<Vec<(i64, String)>> {
        let mut query = self
            .db
            .prepare("SELECT id,name FROM profile_groups ORDER BY id")?;
        Ok(query
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_group(&self, id: Option<i64>, name: &str) -> Result<i64> {
        let name = name.trim();
        ensure!(
            !name.is_empty() && !name.eq_ignore_ascii_case("All"),
            "Choose a group name other than All."
        );
        if let Some(id) = id {
            let changed = self.db.execute(
                "UPDATE OR IGNORE profile_groups SET name=? WHERE id=?",
                (name, id),
            )?;
            ensure!(changed == 1, "Choose a different group name.");
            Ok(id)
        } else {
            let changed = self.db.execute(
                "INSERT OR IGNORE INTO profile_groups(name) VALUES(?)",
                [name],
            )?;
            ensure!(changed == 1, "That group already exists.");
            Ok(self.db.last_insert_rowid())
        }
    }

    pub fn delete_group(&self, id: i64) -> Result<()> {
        self.db
            .execute("DELETE FROM profile_groups WHERE id=?", [id])?;
        Ok(())
    }

    pub fn members(&self, group: i64) -> Result<HashSet<i64>> {
        let mut stmt = self
            .db
            .prepare("SELECT profile_id FROM profile_memberships WHERE group_id=?")?;
        Ok(stmt
            .query_map([group], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_membership(&self, profiles: &[i64], group: i64, member: bool) -> Result<()> {
        let sql = if member {
            "INSERT OR IGNORE INTO profile_memberships VALUES(?,?)"
        } else {
            "DELETE FROM profile_memberships WHERE profile_id=? AND group_id=?"
        };
        let tx = self.db.unchecked_transaction()?;
        for id in profiles {
            tx.execute(sql, (id, group))?;
        }
        tx.commit()?;
        Ok(())
    }

    // keep hidden profiles in their original slots
    pub fn reorder(&self, ordered: &[i64]) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        let ids: HashSet<_> = ordered.iter().copied().collect();
        let slots = tx
            .prepare("SELECT profile_id,position FROM profile_layout ORDER BY position")?
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let positions: Vec<_> = slots
            .into_iter()
            .filter(|(id, _)| ids.contains(id))
            .collect();
        ensure!(
            positions.len() == ordered.len(),
            "Profile list changed. Try again."
        );
        for ((old, position), &id) in positions.into_iter().zip(ordered) {
            if old != id {
                tx.execute(
                    "UPDATE profile_layout SET position=? WHERE profile_id=?",
                    (position, id),
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}
