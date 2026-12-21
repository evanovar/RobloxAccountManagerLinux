use anyhow::Result;
use evanovar_ram::platform::appimage;
use std::{env, fs, process::Command};

#[test]
fn bundled_gtk_settings_stay_out_of_child_processes() -> Result<()> {
    if env::var_os("RAM_TEST_APPIMAGE").is_none() {
        let root = tempfile::tempdir()?;
        let dir = root.path();
        fs::create_dir_all(dir.join("usr/bin"))?;
        fs::create_dir_all(dir.join("usr/lib"))?;
        fs::write(dir.join("usr/bin/evanovar-ram"), "")?;
        fs::write(
            dir.join("usr/lib/loaders.in"),
            "{LIB}/libpixbufloader-svg.so",
        )?;

        // isolate the process environment from other tests
        let status = Command::new(env::current_exe()?)
            .env("RAM_TEST_APPIMAGE", "1")
            .env("APPDIR", dir)
            .env("XDG_DATA_DIRS", "/example/share")
            .env_remove("GDK_PIXBUF_MODULE_FILE")
            .arg("bundled_gtk_settings_stay_out_of_child_processes")
            .status()?;
        assert!(status.success());
        return Ok(());
    }

    let cache = appimage::configure().expect("expected a private pixbuf cache");
    let root = env::var("APPDIR")?;
    assert_eq!(
        fs::read_to_string(cache.path())?,
        format!("{root}/usr/lib/libpixbufloader-svg.so")
    );
    assert_eq!(
        env::var("XDG_DATA_DIRS")?,
        format!("{root}/usr/share:/example/share")
    );
    let output = appimage::host_command("printenv")
        .arg("XDG_DATA_DIRS")
        .output()?;
    assert_eq!(output.stdout, b"/example/share\n");
    let loader = appimage::host_command("printenv")
        .arg("GDK_PIXBUF_MODULE_FILE")
        .output()?;
    assert_eq!(loader.status.code(), Some(1));
    Ok(())
}
