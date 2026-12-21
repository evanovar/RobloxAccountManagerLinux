mod common;
use anyhow::Result;

#[test]
fn rejects_redirected_or_busy_profile() -> Result<()> {
    use std::os::unix::fs::symlink;
    let (tmp, db) = common::temporary_store()?;
    let id = db.pending(None)?;
    let profile = db.directory(id);
    let outside = tmp.path().join("other");
    std::fs::create_dir(&outside)?;
    std::fs::create_dir(db.root.join("profiles"))?;
    symlink(&outside, &profile)?;
    assert!(db.remove(id, |_| panic!("linked profile")).is_err());
    assert!(outside.exists());
    std::fs::remove_file(&profile)?;
    std::fs::create_dir(&profile)?;
    let guard = evanovar_ram::storage::prepare_cache(&profile)?;
    assert!(db.remove(id, |_| panic!("busy profile")).is_err());
    drop(guard);
    assert_eq!(db.list()?.len(), 1);
    db.remove(id, |_| Ok(()))?;
    assert!(!profile.exists());
    Ok(())
}
