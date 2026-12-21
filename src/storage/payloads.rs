// share only published Nightcap game files
use super::files::{files_match, profile_dirs};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs::{self, File, Metadata, Permissions},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

const METADATA: &str = "roblox_payload.json";

struct Payload {
    version: u64,
    id: String,
    directory: PathBuf,
    manifest: PathBuf,
    locks: Vec<File>,
}

impl Drop for Payload {
    fn drop(&mut self) {
        // a concurrent fork may briefly retain the descriptors
        for file in &self.locks {
            let _ = file.unlock();
        }
    }
}

fn directory(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_dir())
}

fn json(path: &Path) -> Result<Value> {
    let meta = path.symlink_metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= 1024 * 1024,
        "Invalid game metadata"
    );
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

impl Payload {
    fn open(profile: &Path, idle: bool) -> Result<Self> {
        let data = profile.join("data");
        let root = data.join("mocktail");
        let store = root.join("payloads");
        ensure!(
            directory(profile) && directory(&data) && directory(&root) && directory(&store),
            "Missing local game store"
        );

        // coordinate with Nightcap's updater and running clients
        let mut locks = Vec::new();
        let mut names = vec![".native-update.lock", ".payload-store.lock"];
        if idle && root.join("android").try_exists()? {
            ensure!(
                directory(&root.join("android")),
                "Invalid Android directory"
            );
            names.push("android/in-use.lock");
        }
        for name in names {
            let path = root.join(name);
            if path.symlink_metadata().is_ok_and(|m| m.is_file()) {
                let file = File::open(path)?;
                file.try_lock()?;
                locks.push(file);
            } else {
                ensure!(!path.try_exists()? && !path.is_symlink(), "Invalid lock");
                let file = File::options()
                    .mode(0o600)
                    .write(true)
                    .create_new(true)
                    .open(path)?;
                file.try_lock()?;
                locks.push(file);
            }
        }
        ensure!(
            !root.join(".previous_good-recovery.json").try_exists()?,
            "Nightcap recovery pending"
        );
        let manifest = root.join("current.json");
        let current = json(&manifest)?;
        let version = current["version_code"]
            .as_u64()
            .context("Missing version")?;
        let build = current["elf_build_id"].as_str().context("Missing build")?;
        ensure!(
            build.len() == 40 && build.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid build"
        );
        let id = format!("{version}-{build}");
        ensure!(
            current["payload_id"] == id && current["payload_path"] == format!("payloads/{id}"),
            "Unexpected game path"
        );
        let directory = store.join(&id);
        ensure!(
            directory.symlink_metadata()?.is_dir(),
            "Invalid game directory"
        );
        let metadata = json(&directory.join(METADATA))?;
        ensure!(
            metadata["package"] == "com.roblox.client"
                && metadata["version_code"] == version
                && metadata["elf_build_id"] == build
                && current["payload_sha256"].is_string()
                && metadata["sha256"]["libroblox"] == current["payload_sha256"],
            "Inconsistent game metadata"
        );
        Ok(Self {
            version,
            id,
            directory,
            manifest,
            locks,
        })
    }

    fn files(&self) -> Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        collect(&self.directory, Path::new(""), &mut files)?;
        Ok(files)
    }
}

fn collect(base: &Path, relative: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    let dir = base.join(relative);
    ensure!(
        dir.symlink_metadata()?.mode() & 0o7777 == 0o555,
        "Unpublished game directory"
    );
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = relative.join(entry.file_name());
        let meta = entry.path().symlink_metadata()?;
        if meta.is_dir() {
            collect(base, &path, files)?;
        } else {
            ensure!(
                meta.is_file() && meta.mode() & 0o7777 == 0o444,
                "Unexpected game file"
            );
            files.push(path);
        }
    }
    Ok(())
}

fn same_inode(a: &Metadata, b: &Metadata) -> bool {
    a.dev() == b.dev() && a.ino() == b.ino()
}

fn replace(source: &Path, dest: &Path, temporary: &Path) -> Result<()> {
    // publish each link atomically and restore the directory mode
    fs::hard_link(source, temporary)?;
    let parent = dest.parent().unwrap();
    let original = parent.metadata()?.permissions();
    fs::set_permissions(parent, Permissions::from_mode(0o755))?;
    let result = fs::rename(temporary, dest);
    fs::set_permissions(parent, original)?;
    result?;
    Ok(())
}

#[derive(Default, Debug)]
pub struct Savings {
    pub files: u64,
    pub bytes: u64,
}

fn merge(source: &Payload, target: &Payload, savings: &mut Savings) -> Result<()> {
    let scratch = tempfile::tempdir_in(target.directory.parent().unwrap())?;
    let temporary = scratch.path().join("link");
    let mut files = source.files()?;
    let mut other = target.files()?;
    files.sort();
    other.sort();
    ensure!(files == other, "Different file sets");
    for path in files {
        if path == Path::new(METADATA) {
            continue;
        }
        let a = source.directory.join(&path);
        let b = target.directory.join(path);
        let left = a.symlink_metadata()?;
        let right = b.symlink_metadata()?;
        if same_inode(&left, &right)
            || left.dev() != right.dev()
            || left.len() != right.len()
            || left.uid() != right.uid()
            || left.gid() != right.gid()
            || !files_match(&a, &b)?
        {
            continue;
        }
        replace(&a, &b, &temporary)?;
        savings.files += 1;
        if right.nlink() == 1 {
            savings.bytes += right.blocks() * 512;
        }
    }
    Ok(())
}

pub fn optimize(profiles: &Path) -> Result<Savings> {
    let mut savings = Savings::default();
    if !directory(profiles) {
        return Ok(savings);
    }
    let mut sources = HashMap::new();
    for profile in profile_dirs(profiles)? {
        let Ok(payload) = Payload::open(&profile, true) else {
            continue;
        };
        if let Some(source) = sources.get(&payload.id) {
            merge(source, &payload, &mut savings)?;
        } else {
            sources.insert(payload.id.clone(), payload);
        }
    }
    Ok(savings)
}

fn seed_from(source: &Payload, data: &Path, updater: &Path) -> Result<()> {
    let stage = tempfile::tempdir_in(data)?;
    let game = stage.path().join("payloads").join(&source.id);
    fs::create_dir_all(&game)?;
    let mut directories = vec![game.clone()];
    for path in source.files()? {
        let dest = game.join(&path);
        let mut parent = dest.parent().unwrap();
        while !parent.exists() {
            directories.push(parent.to_owned());
            parent = parent.parent().unwrap();
        }
        fs::create_dir_all(dest.parent().unwrap())?;
        let original = source.directory.join(&path);
        if path == Path::new(METADATA) {
            fs::copy(original, dest)?;
        } else {
            fs::hard_link(original, dest)?;
        }
    }
    fs::copy(&source.manifest, stage.path().join("current.json"))?;
    let result = crate::platform::appimage::host_command(updater)
        .arg("verify-current")
        .env("MOCKTAIL_DATA_ROOT", stage.path())
        .env("MOCKTAIL_CACHE_ROOT", data.join("../cache/mocktail"))
        .env("MOCKTAIL_STATE_ROOT", data.join("../state/mocktail"))
        .output()?;
    ensure!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).trim() == source.id,
        "Nightcap rejected the staged game"
    );
    let publish = (|| -> Result<()> {
        for dir in &directories {
            fs::set_permissions(dir, Permissions::from_mode(0o555))?;
        }
        let dest = data.join("mocktail");
        ensure!(!dest.try_exists()?, "Profile already initialized");
        fs::rename(stage.path(), dest)?;
        Ok(())
    })();
    if publish.is_err() {
        for dir in directories {
            let _ = fs::set_permissions(dir, Permissions::from_mode(0o755));
        }
    }
    publish
}

pub fn seed(profile: &Path, updater: &Path) -> Result<()> {
    let data = profile.join("data");
    if data.join("mocktail").try_exists()? || !updater.is_file() {
        return Ok(());
    }
    let profiles = profile.parent().context("No profile directory")?;
    let latest = profile_dirs(profiles)?
        .iter()
        .filter_map(|p| Payload::open(p, false).ok())
        .max_by_key(|p| p.version);
    if let Some(source) = latest {
        seed_from(&source, &data, updater)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
