use super::Store;
use crate::storage::MAINTENANCE;
use anyhow::{Context, Result, ensure};
use rustix::fs::{self, AtFlags, Dir, FileType, Mode, OFlags, ResolveFlags};
use std::{ffi::CStr, fs::File};

impl Store {
    pub fn remove(
        &self,
        id: i64,
        clear_external: impl FnOnce(Option<i64>) -> Result<()>,
    ) -> Result<()> {
        let _maintenance = MAINTENANCE.lock().unwrap_or_else(|err| err.into_inner());
        let user = self
            .db
            .query_row(
                "SELECT user_id FROM profiles LEFT JOIN accounts ON profile=id WHERE id=?",
                [id],
                |row| row.get(0),
            )
            .context("Profile no longer exists")?;
        let root = File::open(&self.root)?;
        let name = id.to_string();
        let profiles = open_dir(&root, c"profiles")?;
        let name = std::ffi::CString::new(name)?;
        let directory = match &profiles {
            Some(parent) => open_dir(parent, &name)?,
            None => None,
        };
        let _locks = directory.as_ref().map(lock_profile).transpose()?;
        clear_external(user)?;
        if let (Some(parent), Some(directory)) = (profiles, directory) {
            empty_directory(&directory)
                .context("Could not delete all local files. Retry removal.")?;
            fs::unlinkat(&parent, &name, AtFlags::REMOVEDIR)?;
        }
        self.db.execute("DELETE FROM profiles WHERE id=?", [id])?;
        Ok(())
    }
}

// stay within the profile even when a directory is replaced by a link
fn open_dir(parent: &File, name: &CStr) -> Result<Option<File>> {
    match fs::openat2(
        parent,
        name,
        OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::RDONLY,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV | ResolveFlags::BENEATH,
    ) {
        Ok(fd) => Ok(Some(fd.into())),
        Err(rustix::io::Errno::NOENT) => Ok(None),
        Err(error) => Err(error).context("Expected a local profile directory"),
    }
}

fn lock_profile(directory: &File) -> Result<Vec<File>> {
    let mut locks = Vec::new();
    for name in [
        ".ram-cache.lock",
        "data/mocktail/.native-update.lock",
        "data/mocktail/.payload-store.lock",
        "data/mocktail/android/in-use.lock",
    ] {
        let fd = fs::openat2(
            directory,
            name,
            OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
            ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV | ResolveFlags::BENEATH,
        );
        let file = match fd {
            Ok(fd) => File::from(fd),
            Err(rustix::io::Errno::NOENT) => continue,
            Err(error) => return Err(error.into()),
        };
        ensure!(file.metadata()?.is_file(), "Invalid profile lock");
        file.try_lock()
            .context("Profile is busy. Close Nightcap and retry.")?;
        locks.push(file);
    }
    Ok(locks)
}

fn empty_directory(directory: &File) -> Result<()> {
    // only directories need write access, game files may have other hard links
    fs::fchmod(directory, Mode::RWXU)?;
    for entry in Dir::read_from(directory)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == c"." || name == c".." {
            continue;
        }
        let info = fs::statat(directory, name, AtFlags::SYMLINK_NOFOLLOW)?;
        if FileType::from_raw_mode(info.st_mode) == FileType::Directory {
            if let Some(child) = open_dir(directory, name)? {
                empty_directory(&child)?;
                fs::unlinkat(directory, name, AtFlags::REMOVEDIR)?;
            }
        } else {
            fs::unlinkat(directory, name, AtFlags::empty())?;
        }
    }
    Ok(())
}
