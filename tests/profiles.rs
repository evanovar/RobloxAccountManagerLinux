mod common;
use anyhow::Result;
use evanovar_ram::storage::Store;

#[test]
fn persistent_identity() {
    let tmp = tempfile::tempdir().unwrap();
    let open = || Store::open(tmp.path().join("ram")).unwrap();
    let db = open();
    db.save(None, " A ", "test").unwrap();
    assert!(db.save(None, "a", "").is_err());
    assert!(db.save(None, " ", "").is_err());
    let id = db.list().unwrap()[0].id;
    db.save(Some(id), "B", "note").unwrap();
    db.set_runtime("/test").unwrap();
    drop(db);
    let db = open();
    assert_eq!(db.runtime().unwrap(), "/test");
    let p = &db.list().unwrap()[0];
    assert_eq!((p.id, p.name.as_str(), p.notes.as_str()), (id, "B", "note"));
    db.remove(id, |_| Ok(())).unwrap();
    db.save(None, "B", "").unwrap();
    assert_ne!(db.list().unwrap()[0].id, id);
}

#[test]
fn unique_account() -> Result<()> {
    let (_tmp, db) = common::temporary_store()?;
    let a = db.pending(None)?;
    let b = db.pending(None)?;
    db.link(a, 123)?;
    assert!(db.link(b, 123).is_err());
    db.remove(a, |_| Ok(()))?;
    db.link(b, 123)?;
    db.set_username(b, 123, "Player")?;
    let p = db.list()?.pop().unwrap();
    assert_eq!(p.user_id, Some(123));
    assert_eq!(p.name, "@Player");
    Ok(())
}

#[test]
fn multi_select_migrates_and_persists() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().to_path_buf();
    rusqlite::Connection::open(root.join("ram.sqlite3"))?.execute_batch(
        "CREATE TABLE settings(id INTEGER PRIMARY KEY,runtime TEXT NOT NULL);
         INSERT INTO settings VALUES(1,'/test/mocktail');",
    )?;
    let db = Store::open(root.clone())?;
    assert!(db.multi_select()?);
    db.set_multi_select(false)?;
    drop(db);
    let db = Store::open(root)?;
    assert!(!db.multi_select()?);
    assert_eq!(db.runtime()?, "/test/mocktail");
    Ok(())
}
