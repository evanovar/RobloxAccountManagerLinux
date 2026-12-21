use super::*;
fn sample(profile: &Path) -> Result<PathBuf> {
    let android = profile.join(ANDROID);
    let dir = android.join(PATCHES).join("42");
    fs::create_dir_all(&dir)?;
    File::create(android.join("in-use.lock"))?;
    let file = dir.join("DataModelPatch_42_1_cache");
    fs::write(&file, vec![1; 2 * 1024 * 1024])?;
    Ok(file)
}

#[test]
fn only_share_idle_archives() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let a = sample(&root.join("1"))?;
    let b = sample(&root.join("2"))?;
    let untouched = b.with_file_name("other");
    fs::write(&untouched, b"keep")?;
    let guard = prepare(&root.join("1"))?;
    let running = File::open(root.join("2").join(ANDROID).join("in-use.lock"))?;
    running.lock()?;
    assert_eq!(compact(root)?, 0);
    running.unlock()?;
    guard.unlock()?;
    assert!(compact(root)? > 0);
    assert!(!a.exists() && !b.exists());
    assert_eq!(a.with_added_extension("ram.zst").metadata()?.nlink(), 2);
    assert_eq!(compact(root)?, 0);
    let _one = prepare(&root.join("1"))?;
    assert!(!b.exists());
    let _two = prepare(&root.join("2"))?;
    assert_ne!(a.metadata()?.ino(), b.metadata()?.ino());
    fs::write(a, b"changed")?;
    assert_eq!(fs::read(b)?, vec![1; 2 * 1024 * 1024]);
    assert_eq!(fs::read(untouched)?, b"keep");
    Ok(())
}

#[test]
fn preserve_data_on_restore_failure() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let file = sample(tmp.path())?;
    let archive = file.with_added_extension("ram.zst");
    fs::write(&archive, b"corrupt")?;
    unpack(&archive)?;
    assert_eq!(fs::read(&file)?, vec![1; 2 * 1024 * 1024]);
    fs::remove_file(&file)?;
    fs::write(&archive, b"corrupt")?;
    assert!(unpack(&archive).is_err());
    assert!(archive.exists() && !file.exists());
    Ok(())
}
