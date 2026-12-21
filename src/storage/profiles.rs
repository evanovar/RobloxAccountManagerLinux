mod favorites;
mod groups;
mod removal;

use super::ensure_private_dir;
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension};
use std::path::PathBuf;

pub struct Store {
    db: Connection,
    pub root: PathBuf,
}

#[derive(Clone)]
pub struct Profile {
    pub id: i64,
    pub name: String,
    pub notes: String,
    pub user_id: Option<i64>,
}

impl Store {
    pub fn open(root: PathBuf) -> Result<Self> {
        ensure_private_dir(&root)?;
        let db = Connection::open(root.join("ram.sqlite3"))?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS profiles(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE COLLATE NOCASE, notes TEXT NOT NULL);
            PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS favorite_games(
              place INTEGER NOT NULL, server TEXT NOT NULL, title TEXT NOT NULL,
              universe INTEGER, PRIMARY KEY(place, server));
            CREATE TABLE IF NOT EXISTS accounts(
              profile INTEGER PRIMARY KEY REFERENCES profiles(id) ON DELETE CASCADE,
              user_id INTEGER NOT NULL UNIQUE CHECK(user_id>0));
            CREATE TABLE IF NOT EXISTS settings(id INTEGER PRIMARY KEY, runtime TEXT NOT NULL);
            INSERT OR IGNORE INTO settings(id,runtime) VALUES(1,'');
            CREATE TABLE IF NOT EXISTS profile_groups(
              id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE COLLATE NOCASE);
            CREATE TABLE IF NOT EXISTS profile_layout(
              profile_id INTEGER PRIMARY KEY REFERENCES profiles(id) ON DELETE CASCADE,
              group_id INTEGER REFERENCES profile_groups(id) ON DELETE SET NULL,
              position INTEGER NOT NULL);
            BEGIN;
            CREATE TABLE IF NOT EXISTS profile_memberships(
              profile_id INTEGER REFERENCES profiles(id) ON DELETE CASCADE,
              group_id INTEGER REFERENCES profile_groups(id) ON DELETE CASCADE,
              PRIMARY KEY(profile_id, group_id)) WITHOUT ROWID;
            INSERT OR IGNORE INTO profile_memberships(profile_id,group_id)
            SELECT profile_id,group_id FROM profile_layout WHERE group_id IS NOT NULL;
            UPDATE profile_layout SET group_id=NULL WHERE group_id IS NOT NULL;
            COMMIT;
            CREATE TRIGGER IF NOT EXISTS append_profile AFTER INSERT ON profiles BEGIN
              INSERT INTO profile_layout(profile_id,position)
              SELECT NEW.id,COALESCE(MAX(position),0)+1 FROM profile_layout;
            END;
            INSERT INTO profile_layout(profile_id,position)
            SELECT id,(SELECT COALESCE(MAX(position),0) FROM profile_layout)
                      + ROW_NUMBER() OVER (ORDER BY name)
            FROM profiles WHERE id NOT IN (SELECT profile_id FROM profile_layout);",
        )?;
        let has_multi_select: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('settings') WHERE name='multi_select')",
            [],
            |row| row.get(0),
        )?;
        if !has_multi_select {
            db.execute(
                "ALTER TABLE settings ADD COLUMN multi_select INTEGER NOT NULL DEFAULT 1",
                [],
            )?;
        }
        Ok(Self { db, root })
    }

    pub fn multi_select(&self) -> Result<bool> {
        Ok(self
            .db
            .query_row("SELECT multi_select FROM settings WHERE id=1", [], |row| {
                row.get(0)
            })?)
    }

    pub fn set_multi_select(&self, enabled: bool) -> Result<()> {
        self.db
            .execute("UPDATE settings SET multi_select=? WHERE id=1", [enabled])?;
        Ok(())
    }

    pub fn runtime(&self) -> Result<String> {
        Ok(self
            .db
            .query_row("SELECT runtime FROM settings WHERE id=1", [], |row| {
                row.get(0)
            })?)
    }

    pub fn set_runtime(&self, path: &str) -> Result<()> {
        self.db
            .execute("UPDATE settings SET runtime=? WHERE id=1", [path])?;
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<Profile>> {
        let mut stmt = self.db.prepare(
            "SELECT id,name,notes,user_id FROM profiles
                      JOIN profile_layout ON profile_id=id
                      LEFT JOIN accounts ON profile=id ORDER BY position",
        )?;
        Ok(stmt
            .query_map([], |r| {
                Ok(Profile {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    notes: r.get(2)?,
                    user_id: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn save(&self, id: Option<i64>, name: &str, notes: &str) -> Result<()> {
        let name = name.trim();
        ensure!(!name.is_empty(), "Enter a profile name.");
        let notes = notes.trim();
        let changed = if let Some(id) = id {
            self.db.execute(
                "UPDATE OR IGNORE profiles SET name=?, notes=? WHERE id=?",
                (name, notes, id),
            )?
        } else {
            self.db.execute(
                "INSERT OR IGNORE INTO profiles(name,notes) VALUES(?,?)",
                (name, notes),
            )?
        };
        ensure!(changed == 1, "Choose a different profile name.");
        Ok(())
    }

    pub fn pending(&self, group: Option<i64>) -> Result<i64> {
        let tx = self.db.unchecked_transaction()?;
        let id = tx.query_row(
            "INSERT INTO profiles(name, notes)
             VALUES('New account ' || lower(hex(randomblob(4))), '')
             RETURNING id",
            [],
            |row| row.get(0),
        )?;
        if let Some(group) = group {
            tx.execute("INSERT INTO profile_memberships VALUES(?,?)", (id, group))?;
        }
        tx.commit()?;
        Ok(id)
    }

    pub fn link(&self, id: i64, user: i64) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        if let Some(existing) = tx
            .query_row(
                "SELECT user_id FROM accounts WHERE profile=?",
                [id],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
        {
            ensure!(
                existing == user,
                "This profile belongs to a different Roblox account."
            );
            return Ok(());
        }
        ensure!(
            tx.execute(
                "INSERT OR IGNORE INTO accounts(profile,user_id) VALUES(?,?)",
                (id, user)
            )? == 1,
            "This Roblox account is already linked."
        );
        tx.execute(
            "UPDATE OR IGNORE profiles SET name=? WHERE id=?",
            (format!("Roblox {user}"), id),
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_username(&self, id: i64, user: i64, username: &str) -> Result<()> {
        self.db.execute(
            "UPDATE OR IGNORE profiles SET name=? WHERE id=? AND name=?",
            (format!("@{username}"), id, format!("Roblox {user}")),
        )?;
        Ok(())
    }

    pub fn directory(&self, id: i64) -> PathBuf {
        self.root.join("profiles").join(id.to_string())
    }
}
