use anyhow::Result;
use evanovar_ram::nightcap::{Event, Nightcap};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
};

fn stamp(path: &Path) -> Result<(u64, u64, u64, i64, i64)> {
    let m = path.symlink_metadata()?;
    Ok((m.dev(), m.ino(), m.len(), m.ctime(), m.ctime_nsec()))
}

#[test]
fn native_account_login() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let prefix = tmp.path().join("usr");
    for dir in ["bin", "lib/mocktail", "share/mocktail"] {
        fs::create_dir_all(prefix.join(dir))?;
    }
    let file = prefix.join("bin/mocktail");
    fs::write(
        &file,
        r#"#!/bin/sh
set -eu
if [ "${1:-}" = "--help" ]; then echo "--windowed"; exit; fi
test -d "$PWD/lib/mocktail"
test -d "$PWD/share/mocktail"
test "$MOCKTAIL_NATIVE_LOGIN" = 0
test "$#" -eq 0
echo '  [engine] NativeSettings userId=222'
echo '  [auth] typed Roblox identity resolved for production VM'
echo '  [engine] NativeSettings userId=0'
echo '  [engine] NativeSettings userId=123456'
"#,
    )?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700))?;
    let runtime = Nightcap::resolve(file.to_str().unwrap())?;
    let profile = tmp.path().join("account");
    let mut process = runtime.launch(&profile, None, true)?;
    assert!(process.child.wait()?.success());
    assert!(matches!(process.events.recv()?, Event::User(123456)));
    let staged = profile.join("bin/mocktail");
    let initial = stamp(&staged)?;
    let cmd = runtime.command(&profile, Some("roblox://experiences/start?placeId=42"))?;
    assert_eq!(stamp(&staged)?, initial);
    fs::write(&file, "#!/bin/sh\necho --play\n")?;
    let upgraded = runtime.command(&profile, None)?;
    assert_ne!(stamp(&staged)?, initial);
    assert_eq!(upgraded.get_args().collect::<Vec<_>>(), ["--play"]);
    assert_eq!(
        cmd.get_args().collect::<Vec<_>>(),
        ["--launch-uri", "roblox://experiences/start?placeId=42"]
    );
    Ok(())
}
