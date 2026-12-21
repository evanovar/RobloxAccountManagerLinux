// only versioned DataModel patches are safe to rebuild
use anyhow::{Context, Result, ensure};
use std::{
    collections::HashMap,
    fs::{self, File, Permissions},
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const ANDROID: &str = "data/mocktail/android";
const PATCHES: &str = "data/files/ota_rbxm_decompressed_cache";
const SUFFIX: &str = ".ram.zst";
const MAX_SIZE: u64 = 512 * 1024 * 1024;

fn archived(path: &Path) -> bool {
    path.as_os_str()
        .as_encoded_bytes()
        .ends_with(SUFFIX.as_bytes())
}

fn plain_dir(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_dir())
}

pub fn patches(profile: &Path) -> Result<Vec<PathBuf>> {
    let mut base = profile.to_owned();
    for part in Path::new(ANDROID).join(PATCHES).iter() {
        base.push(part);
        if !plain_dir(&base) {
            return Ok(Vec::new());
        }
    }
    let mut paths = Vec::new();
    for dir in fs::read_dir(base)? {
        let dir = dir?;
        let version = dir.file_name().to_string_lossy().into_owned();
        if !dir.file_type()?.is_dir() || !version.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let prefix = format!("DataModelPatch_{version}_");
        for entry in fs::read_dir(dir.path())? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type()?.is_file()
                && name
                    .strip_suffix(SUFFIX)
                    .unwrap_or(&name)
                    .strip_prefix(&prefix)
                    .and_then(|s| s.strip_suffix("_cache"))
                    .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            {
                paths.push(entry.path());
            }
        }
    }
    Ok(paths)
}

fn lock_file(profile: &Path) -> Result<File> {
    Ok(File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(profile.join(".ram-cache.lock"))?)
}

fn decoder(file: File) -> Result<impl Read> {
    let mut reader = zstd::Decoder::new(file)?;
    reader.window_log_max(24)?;
    Ok(reader.take(MAX_SIZE + 1))
}

fn pack(path: &Path) -> Result<u64> {
    let mut input = File::open(path)?;
    let before = input.metadata()?;
    if before.nlink() != 1 || !(1024 * 1024..=MAX_SIZE).contains(&before.len()) {
        return Ok(0);
    }
    let parent = path.parent().unwrap();
    let archive = path.with_added_extension("ram.zst");
    let temp = NamedTempFile::new_in(parent)?;
    let mut encoder = zstd::Encoder::new(temp.as_file(), 1)?;
    encoder.include_checksum(true)?;
    encoder.set_pledged_src_size(Some(before.len()))?;
    io::copy(&mut input, &mut encoder)?;
    encoder.finish()?;
    temp.as_file().sync_data()?;
    let blocks = temp.as_file().metadata()?.blocks();
    if blocks >= before.blocks() {
        return Ok(0);
    }

    // verify a complete round trip before unlinking the writable file
    let mut check = decoder(temp.reopen()?)?;
    let mut original = File::open(path)?;
    let mut a = vec![0; 128 * 1024];
    let mut b = vec![0; a.len()];
    loop {
        let n = original.read(&mut a)?;
        if n == 0 {
            break;
        }
        check.read_exact(&mut b[..n])?;
        ensure!(a[..n] == b[..n], "Patch verification failed");
    }
    let after = path.symlink_metadata()?;
    ensure!(
        check.read(&mut b)? == 0
            && before.ino() == after.ino()
            && before.modified()? == after.modified()?,
        "Patch changed while compressing"
    );
    temp.as_file().set_modified(before.modified()?)?;
    temp.as_file()
        .set_permissions(Permissions::from_mode(0o400))?;
    temp.as_file().sync_all()?;
    temp.persist(archive)?;
    File::open(parent)?.sync_all()?;
    fs::remove_file(path)?;
    Ok((before.blocks() - blocks) * 512)
}

fn unpack(archive: &Path) -> Result<()> {
    let dest = archive.with_extension("").with_extension("");
    // a previous interrupted restore may already have published a newer copy
    if dest.symlink_metadata().is_ok_and(|m| m.is_file()) {
        fs::remove_file(archive)?;
        return Ok(());
    }
    let input = File::open(archive)?;
    let modified = input.metadata()?.modified()?;
    let parent = archive.parent().unwrap();
    let mut temp = NamedTempFile::new_in(parent)?;
    let size = io::copy(&mut decoder(input)?, &mut temp)?;
    ensure!((1..=MAX_SIZE).contains(&size), "Invalid patch size");
    temp.as_file().set_modified(modified)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(dest)?;
    File::open(parent)?.sync_all()?;
    fs::remove_file(archive)?;
    Ok(())
}

pub fn prepare(profile: &Path) -> Result<File> {
    let guard = lock_file(profile)?;
    guard.lock_shared()?;
    for path in patches(profile)? {
        if archived(&path) {
            unpack(&path).context("Could not restore the local Roblox patch cache")?;
        }
    }
    Ok(guard)
}

fn share(source: &Path, target: &Path) -> Result<u64> {
    let before = target.symlink_metadata()?;
    if before.nlink() != 1 || before.mode() & 0o777 != 0o400 {
        return Ok(0);
    }
    let parent = target.parent().unwrap();
    let scratch = tempfile::tempdir_in(parent)?;
    let link = scratch.path().join("patch");
    if fs::hard_link(source, &link).is_err() {
        return Ok(0);
    }
    let linked = link.symlink_metadata()?;
    if linked.is_file()
        && linked.mode() & 0o777 == 0o400
        && linked.len() == before.len()
        && crate::storage::files::files_match(&link, target)?
    {
        fs::rename(link, target)?;
        return Ok(before.blocks() * 512);
    }
    Ok(0)
}

pub fn compact(profiles: &Path) -> Result<u64> {
    if !plain_dir(profiles) {
        return Ok(0);
    }
    let mut sources: HashMap<std::ffi::OsString, PathBuf> = HashMap::new();
    let mut saved = 0;
    for profile in crate::storage::files::profile_dirs(profiles)? {
        let guard = lock_file(&profile)?;
        if guard.try_lock().is_err() {
            continue;
        }
        let paths = patches(&profile)?;
        if paths.is_empty() {
            continue;
        }
        let native = profile.join(ANDROID).join("in-use.lock");
        let Ok(native) = File::options()
            .read(true)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(native)
        else {
            continue;
        };
        if native.try_lock().is_err() {
            continue;
        }
        for path in paths {
            if !archived(&path) && path.is_file() {
                saved += pack(&path)?;
            }
        }
        for archive in patches(&profile)? {
            let name = archive.file_name().unwrap().to_owned();
            if !archived(&archive) {
                continue;
            }
            if let Some(source) = sources.get(&name) {
                saved += share(source, &archive)?;
            } else {
                sources.insert(name, archive);
            }
        }
    }
    Ok(saved)
}

#[cfg(test)]
mod tests;
