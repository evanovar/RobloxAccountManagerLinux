use adw::glib;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    io::Write,
    path::PathBuf,
    process::Command,
    sync::OnceLock,
};

static HOST_ENV: OnceLock<[(&str, Option<OsString>); 2]> = OnceLock::new();

// resolve GTK resources after the AppImage is mounted
pub fn configure() -> Option<tempfile::NamedTempFile> {
    let root = PathBuf::from(env::var_os("APPDIR")?);
    if !root.join("usr/bin/evanovar-ram").is_file() {
        return None;
    }
    let keys = ["XDG_DATA_DIRS", "GDK_PIXBUF_MODULE_FILE"];
    HOST_ENV.set(keys.map(|key| (key, env::var_os(key)))).ok()?;
    let dirs = env::var_os("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let paths =
        env::join_paths(std::iter::once(root.join("usr/share")).chain(env::split_paths(&dirs)))
            .ok()?;
    glib::setenv("XDG_DATA_DIRS", paths, true).ok()?;

    // older pixbuf versions use a separate SVG module
    let lib = root.join("usr/lib");
    let template = fs::read_to_string(lib.join("loaders.in")).ok()?;
    let mut cache = tempfile::NamedTempFile::new().ok()?;
    cache
        .write_all(template.replace("{LIB}", lib.to_str()?).as_bytes())
        .ok()?;
    glib::setenv("GDK_PIXBUF_MODULE_FILE", cache.path(), true).ok()?;
    Some(cache)
}

pub fn host_command(executable: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(executable);
    if let Some(settings) = HOST_ENV.get() {
        for (key, original) in settings {
            match original {
                Some(value) => command.env(key, value),
                None => command.env_remove(key),
            };
        }
    }
    command
}
