mod destination;
pub(crate) mod keyring;
pub use destination::Destination;

use crate::storage::ensure_private_dir;
use anyhow::{Context, Result, ensure};
use nix::{
    sys::signal::{Signal, killpg},
    unistd::Pid,
};
use std::{
    env, fs,
    io::{BufRead, BufReader, Read},
    os::unix::{
        fs::{MetadataExt, PermissionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
};

#[derive(Clone)]
pub struct Nightcap {
    pub path: PathBuf,
    pub image: bool,
}

fn executable(path: &Path) -> bool {
    path.is_absolute()
        && path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn stamp(path: &Path) -> Result<serde_json::Value> {
    let m = path.symlink_metadata()?;
    ensure!(m.is_file(), "Expected a regular executable");
    Ok(serde_json::json!([
        m.dev(),
        m.ino(),
        m.len(),
        m.ctime(),
        m.ctime_nsec()
    ]))
}

// concurrent forks can briefly inherit a staged file's write handle
fn start_executable<T>(mut run: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    for delay in [2, 5, 10, 20] {
        match run() {
            Err(e) if e.raw_os_error() == Some(nix::libc::ETXTBSY) => {
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
            result => return result,
        }
    }
    run()
}

// older Nightcap versions reject --play
fn probe_play(cmd: &Command, root: &Path) -> Result<bool> {
    let mut probe = Command::new(cmd.get_program());
    for (key, value) in cmd.get_envs() {
        if let Some(value) = value {
            probe.env(key, value);
        } else {
            probe.env_remove(key);
        }
    }
    probe.current_dir(root).arg("--help");
    let help = start_executable(|| probe.output())?;
    ensure!(help.status.success(), "Nightcap --help failed");
    Ok(String::from_utf8_lossy(&help.stdout)
        .lines()
        .any(|line| line.split_whitespace().next() == Some("--play")))
}

impl Nightcap {
    pub fn resolve(value: &str) -> Result<Self> {
        let path = if value.trim().is_empty() {
            env::split_paths(&env::var_os("PATH").unwrap_or_default())
                .map(|dir| dir.join("mocktail"))
                .find(|p| executable(p))
                .context("Choose a Nightcap AppImage or install mocktail on PATH.")?
        } else {
            PathBuf::from(value.trim())
        };
        ensure!(
            executable(&path),
            "Choose an executable Nightcap file with an absolute path."
        );
        let image = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("appimage"));
        Ok(Self { path, image })
    }

    pub fn command(&self, root: &Path, uri: Option<&str>) -> Result<Command> {
        ensure_private_dir(root)?;
        // nightcap locks each executable path separately
        let dest = if self.image {
            root.join("Nightcap.AppImage")
        } else {
            let prefix = self
                .path
                .parent()
                .and_then(Path::parent)
                .context("Missing install prefix")?;
            ensure!(
                self.path.ends_with("bin/mocktail"),
                "Select the installed bin/mocktail or a Nightcap AppImage."
            );
            // preserve helper and metadata paths
            for subdir in ["lib", "share"] {
                let base = root.join(subdir);
                ensure_private_dir(&base)?;
                let link = base.join("mocktail");
                let source = prefix.join(subdir).join("mocktail");
                ensure!(source.is_dir(), "Cannot find {}", source.display());
                if link.read_link().ok().as_ref() != Some(&source) {
                    if link.is_symlink() {
                        fs::remove_file(&link)?;
                    }
                    std::os::unix::fs::symlink(source, link)?;
                }
            }
            ensure_private_dir(&root.join("bin"))?;
            root.join("bin/mocktail")
        };
        let cache = root.join(".ram-launch.json");
        let source = stamp(&self.path.canonicalize()?)?;
        let cached = fs::read(&cache)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
        let supports_play = cached
            .filter(|info| {
                info["source"] == source
                    && stamp(&dest).is_ok_and(|current| info["copy"] == current)
            })
            .and_then(|info| info["play"].as_bool());
        if supports_play.is_none() {
            let stage = tempfile::NamedTempFile::new_in(root)?;
            fs::copy(&self.path, stage.path()).context("Could not stage Nightcap")?;
            stage
                .as_file()
                .set_permissions(fs::Permissions::from_mode(0o700))?;
            drop(stage.persist(&dest)?);
        }
        let mut cmd = crate::platform::appimage::host_command(&dest);
        cmd.current_dir(root).process_group(0);
        crate::platform::restore_renderer(&mut cmd);
        // keep inherited login settings out of this profile
        for key in env::vars_os().map(|(key, _)| key) {
            if key.as_encoded_bytes().starts_with(b"MOCKTAIL_") {
                cmd.env_remove(key);
            }
        }
        for key in ["APPIMAGE", "APPDIR", "ROBLOX_LIB_PATH"] {
            cmd.env_remove(key);
        }
        for kind in ["CONFIG", "DATA", "CACHE", "STATE"] {
            let base = root.join(kind.to_ascii_lowercase());
            ensure_private_dir(&base)?;
            cmd.env(format!("XDG_{kind}_HOME"), &base)
                .env(format!("MOCKTAIL_{kind}_ROOT"), base.join("mocktail"));
        }
        cmd.env("MOCKTAIL_AUTH_ROOT", root.join("data/mocktail/auth"));
        let play = if let Some(play) = supports_play {
            play
        } else {
            let play = probe_play(&cmd, root)?;
            let info = serde_json::json!({"source":source,"copy":stamp(&dest)?,"play":play});
            let stage = tempfile::NamedTempFile::new_in(root)?;
            serde_json::to_writer(stage.as_file(), &info)?;
            stage.persist(&cache)?;
            play
        };
        if play {
            cmd.arg("--play");
        }
        if !self.image
            && let Err(error) =
                crate::storage::seed(root, &root.join("lib/mocktail/mocktail_updater"))
        {
            crate::logging::Level::Warning
                .log(format!("Nightcap will handle game setup. {error:#}"));
        }
        if let Some(uri) = uri {
            cmd.arg("--launch-uri").arg(uri);
        }
        Ok(cmd)
    }

    pub fn launch(&self, root: &Path, uri: Option<&str>, login: bool) -> Result<Process> {
        ensure_private_dir(root)?;
        let cache_guard = crate::storage::prepare_cache(root)?;
        let mut cmd = self.command(root, uri)?;
        if !self.image && env::var_os("RAM_DEFAULT_ALLOCATOR").is_none() {
            crate::platform::memory::tune(&mut cmd);
        }
        if login {
            cmd.env("MOCKTAIL_NATIVE_LOGIN", "0");
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = start_executable(|| cmd.spawn()).context("Could not start Nightcap")?;
        let pid = child.id();
        let stdout = child.stdout.take().unwrap();
        let (tx, events) = mpsc::channel();
        std::thread::spawn(move || {
            if let Err(error) = watch_identity(BufReader::new(stdout), tx) {
                crate::logging::Level::Warning.log(format!(
                    "Could not read Nightcap events for PID {pid}. {error}"
                ));
            }
        });
        Ok(Process {
            child,
            events,
            _cache_guard: cache_guard,
        })
    }
}

fn watch_identity(mut output: impl BufRead, events: mpsc::Sender<Event>) -> std::io::Result<()> {
    let mut authenticated = false;
    let mut bytes = Vec::with_capacity(512);
    loop {
        bytes.clear();
        // bound memory even if the game emits a very long log line
        if output.by_ref().take(4096).read_until(b'\n', &mut bytes)? == 0 {
            return Ok(());
        }
        if bytes.len() == 4096 && !bytes.ends_with(b"\n") {
            output.skip_until(b'\n')?;
            continue;
        }
        let Ok(line) = std::str::from_utf8(&bytes) else {
            continue;
        };
        match line.trim() {
            "[auth] typed Roblox identity resolved for production VM" => authenticated = true,
            "[auth] explicit guest identity selected for production VM"
            | "[auth] desktop sign-in window closed; continuing as guest" => {
                authenticated = false;
                let _ = events.send(Event::Guest);
            }
            line if authenticated => {
                if let Some(id) = line
                    .strip_prefix("[engine] NativeSettings userId=")
                    .and_then(|s| s.parse::<i64>().ok())
                    .filter(|id| *id > 0)
                {
                    let _ = events.send(Event::User(id));
                    authenticated = false;
                }
            }
            _ => (),
        }
    }
}

pub enum Event {
    Guest,
    User(i64),
}
pub struct Process {
    _cache_guard: fs::File,
    pub child: Child,
    pub events: mpsc::Receiver<Event>,
}

pub fn stop(child: &mut Child) -> Result<()> {
    if child.try_wait()?.is_none() {
        killpg(Pid::from_raw(child.id() as i32), Signal::SIGTERM)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
