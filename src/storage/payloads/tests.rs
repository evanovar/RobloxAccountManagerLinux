use super::*;
use serde_json::json;

fn publish(profile: &Path, version: u64, asset: &str) -> Result<PathBuf> {
    let root = profile.join("data/mocktail");
    let build = "b".repeat(40);
    let id = format!("{version}-{build}");
    let dir = root.join("payloads").join(&id);
    fs::create_dir_all(dir.join("assets"))?;
    let manifest = json!({"version_code":version,"elf_build_id":build,"payload_id":id,
            "payload_path":format!("payloads/{id}"),"payload_sha256":"hash"});
    let meta = json!({"package":"com.roblox.client","version_code":version,"elf_build_id":build,
            "sha256":{"libroblox":"hash"}});
    fs::write(root.join("current.json"), manifest.to_string())?;
    fs::write(dir.join(METADATA), meta.to_string())?;
    fs::write(dir.join("libroblox.so"), version.to_string())?;
    fs::write(dir.join("assets/tile"), asset)?;
    for path in [METADATA, "libroblox.so", "assets/tile"] {
        fs::set_permissions(dir.join(path), Permissions::from_mode(0o444))?;
    }
    for path in [dir.join("assets"), dir.clone()] {
        fs::set_permissions(path, Permissions::from_mode(0o555))?;
    }
    Ok(dir)
}

fn unlock_tree(dir: &Path) -> Result<()> {
    for path in [dir, &dir.join("assets")] {
        fs::set_permissions(path, Permissions::from_mode(0o755))?;
    }
    Ok(())
}

#[test]
fn migration_and_rollback() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let profiles = temp.path();
    let a = publish(&profiles.join("1"), 1, "abc")?;
    let b = publish(&profiles.join("2"), 1, "def")?;
    let current = profiles.join("2/data/mocktail/current.json");
    let old = fs::read(&current)?;
    let lock = Payload::open(&profiles.join("1"), true)?;
    assert_eq!(optimize(profiles)?.files, 0);
    drop(lock);
    assert_eq!(optimize(profiles)?.files, 1);
    assert_eq!(optimize(profiles)?.files, 0);
    assert_eq!(a.join("libroblox.so").metadata()?.nlink(), 2);
    assert_eq!(b.join(METADATA).metadata()?.nlink(), 1);
    assert_eq!(fs::read_to_string(b.join("assets/tile"))?, "def");
    assert_eq!(b.metadata()?.mode() & 0o777, 0o555);

    let update = publish(&profiles.join("2"), 2, "abc")?;
    assert_eq!(optimize(profiles)?.files, 0);
    assert_eq!(fs::read_to_string(a.join("libroblox.so"))?, "1");
    fs::write(current, old)?;
    assert_eq!(Payload::open(&profiles.join("2"), true)?.directory, b);
    unlock_tree(&a)?;
    fs::remove_dir_all(a)?;
    assert_eq!(fs::read_to_string(b.join("libroblox.so"))?, "1");
    assert_eq!(b.join("libroblox.so").metadata()?.nlink(), 1);
    unlock_tree(&b)?;
    unlock_tree(&update)?;
    Ok(())
}

#[test]
fn reject_unsafe_or_failed_seed() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("1");
    let dest = temp.path().join("2");
    let game = publish(&source, 1, "abc")?;
    fs::create_dir_all(dest.join("data"))?;
    assert!(seed(&dest, Path::new("/bin/false")).is_err());
    assert!(!dest.join("data/mocktail").exists());
    assert_eq!(game.join("libroblox.so").metadata()?.nlink(), 1);
    let tile = game.join("assets/tile");
    fs::set_permissions(&tile, Permissions::from_mode(0o644))?;
    assert!(Payload::open(&source, false)?.files().is_err());
    unlock_tree(&game)?;
    fs::remove_file(&tile)?;
    std::os::unix::fs::symlink("/dev/null", &tile)?;
    fs::set_permissions(game.join("assets"), Permissions::from_mode(0o555))?;
    fs::set_permissions(&game, Permissions::from_mode(0o555))?;
    assert!(Payload::open(&source, false)?.files().is_err());
    unlock_tree(&game)?;
    Ok(())
}

#[test]
fn removal_preserves_shared_games_and_other_profiles() -> Result<()> {
    use crate::storage::Store;
    let tmp = tempfile::tempdir()?;
    let db = Store::open(tmp.path().join("ram"))?;
    let group = db.save_group(None, "Test")?;
    let a = db.pending(Some(group))?;
    let b = db.pending(Some(group))?;
    db.link(a, 123)?;
    db.link(b, 456)?;
    let first = db.directory(a);
    let second = db.directory(b);
    let game_a = publish(&first, 1, "tile")?;
    let game_b = publish(&second, 1, "tile")?;
    for profile in [&first, &second] {
        for sub in ["data/mocktail/auth", "config", "state", "cache"] {
            fs::create_dir_all(profile.join(sub))?;
            fs::write(profile.join(sub).join("test"), b"local")?;
        }
    }
    std::os::unix::fs::symlink(&second, first.join("other"))?;
    optimize(&db.root.join("profiles"))?;
    let shared = game_b.join("libroblox.so");
    let original = shared.metadata()?;
    assert_eq!(
        original.ino(),
        game_a.join("libroblox.so").metadata()?.ino()
    );
    assert_eq!(original.nlink(), 2);
    let lock = Payload::open(&first, true)?;
    assert!(db.remove(a, |_| panic!("locked profile")).is_err());
    drop(lock);
    assert!(db.remove(a, |_| anyhow::bail!("locked keyring")).is_err());
    assert!(first.exists());
    assert_eq!(db.list()?.len(), 2);
    db.remove(a, |user| {
        assert_eq!(user, Some(123));
        Ok(())
    })?;
    assert!(!first.exists());
    assert_eq!(db.list()?.len(), 1);
    assert_eq!(db.list()?[0].user_id, Some(456));
    assert_eq!(db.members(group)?, std::collections::HashSet::from([b]));
    assert_eq!(shared.metadata()?.nlink(), 1);
    assert_eq!(shared.metadata()?.mode(), original.mode());
    assert_eq!(shared.metadata()?.ino(), original.ino());
    assert_eq!(fs::read_to_string(&shared)?, "1");
    assert_eq!(
        fs::read_to_string(second.join("data/mocktail/auth/test"))?,
        "local"
    );
    assert_eq!(Payload::open(&second, true)?.directory, game_b);
    unlock_tree(&game_b)?;
    Ok(())
}
