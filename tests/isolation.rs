use anyhow::Result;
use evanovar_ram::nightcap::{Destination, Nightcap, stop};
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
fn isolated_processes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let file = tmp.path().join("fake runtime.AppImage");
    fs::write(
        &file,
        r#"#!/bin/sh
set -eu
if [ "${1:-}" = "--help" ]; then echo "--play"; exit; fi
test "$XDG_DATA_HOME/mocktail/auth" = "$MOCKTAIL_AUTH_ROOT"
test "$MOCKTAIL_DATA_ROOT" = "$PWD/data/mocktail"
test "$MOCKTAIL_CONFIG_ROOT" = "$PWD/config/mocktail"
test "$MOCKTAIL_STATE_ROOT" = "$PWD/state/mocktail"
test "$MOCKTAIL_CACHE_ROOT" = "$PWD/cache/mocktail"
test "$0" = "$PWD/Nightcap.AppImage"
printf '%s\n' "$@" > args
touch ready
exec sleep 10
"#,
    )?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700))?;
    let cap = Nightcap::resolve(file.to_str().unwrap())?;
    let a = tmp.path().join("1");
    let b = tmp.path().join("2");
    let mut first = cap
        .launch(&a, Destination::Place(42).uri()?.as_deref(), false)?
        .child;
    let mut second = cap.launch(&b, None, false)?.child;
    for _ in 0..200 {
        if a.join("ready").exists() && b.join("ready").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    stop(&mut first)?;
    first.wait()?;
    assert!(second.try_wait()?.is_none());
    stop(&mut second)?;
    second.wait()?;
    assert_eq!(
        fs::read_to_string(a.join("args"))?,
        "--play\n--launch-uri\nroblox://experiences/start?placeId=42\n"
    );
    assert_eq!(fs::read_to_string(b.join("args"))?, "--play\n");
    assert_eq!(fs::metadata(a)?.permissions().mode() & 0o777, 0o700);
    Ok(())
}
