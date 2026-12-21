use super::*;

#[test]
fn ignore_oversized_lines() -> Result<()> {
    let mut log = vec![b'x'; 100_000];
    log.extend_from_slice(b"\n[auth] typed Roblox identity resolved for production VM\n[engine] NativeSettings userId=42\n");
    let (tx, rx) = mpsc::channel();
    watch_identity(log.as_slice(), tx)?;
    assert!(matches!(rx.recv()?, Event::User(42)));
    Ok(())
}
