use anyhow::Result;
use evanovar_ram::storage::Store;
use std::collections::HashSet;

#[test]
fn migrate_and_organize_profiles() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().to_path_buf();
    let old = rusqlite::Connection::open(root.join("ram.sqlite3"))?;
    old.execute_batch(
        "CREATE TABLE profiles(id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL UNIQUE COLLATE NOCASE, notes TEXT NOT NULL);
        INSERT INTO profiles(name,notes) VALUES ('C',''),('A',''),('B','note');",
    )?;
    drop(old);
    let db = Store::open(root.clone())?;
    let order = |db: &Store| {
        db.list()
            .unwrap()
            .into_iter()
            .map(|p| p.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&db), [2, 3, 1]);
    let group = db.save_group(None, "Main")?;
    assert!(db.save_group(None, "main").is_err());
    db.set_membership(&[2, 1], group, true)?;
    let other = db.save_group(None, "Other")?;
    db.set_membership(&[1, 2], other, true)?;
    db.set_membership(&[2], other, false)?;
    rusqlite::Connection::open(root.join("ram.sqlite3"))?.execute(
        "UPDATE profile_layout SET group_id=? WHERE profile_id=3",
        [group],
    )?;
    db.link(2, 100)?;
    db.reorder(&[1, 2])?;
    assert!(db.reorder(&[1, 1]).is_err());
    db.save_group(Some(group), "Players")?;
    let new = db.pending(Some(group))?;
    drop(db);
    let db = Store::open(root)?;
    assert_eq!(order(&db), [1, 3, 2, new]);
    assert_eq!(
        db.groups()?,
        [(group, "Players".to_owned()), (other, "Other".to_owned())]
    );
    assert_eq!(db.members(group)?, HashSet::from([1, 2, 3, new]));
    db.set_membership(&[3], group, false)?;
    let root = db.root.clone();
    drop(db);
    let db = Store::open(root)?;
    assert!(!db.members(group)?.contains(&3));
    db.delete_group(group)?;
    let profiles = db.list()?;
    assert!(db.members(group)?.is_empty());
    assert_eq!(db.members(other)?, HashSet::from([1]));
    assert_eq!(profiles[2].user_id, Some(100));
    assert_eq!(profiles[1].notes, "note");
    assert_eq!(order(&db), [1, 3, 2, new]);
    Ok(())
}
