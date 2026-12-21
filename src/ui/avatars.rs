use crate::{
    roblox::{self, MAX_BYTES},
    storage::Profile,
};
use adw::gtk::{gdk, gio, glib, prelude::*};
use adw::prelude::ActionRowExt;
use std::{collections::HashMap, fs, io::Write, path::PathBuf, rc::Rc, time::Duration};

const WEEK: Duration = Duration::from_secs(7 * 86400);

fn cache_path(id: i64) -> PathBuf {
    glib::user_cache_dir()
        .join("evanovar-ram/avatars")
        .join(format!("{id}.png"))
}

pub(super) fn remove(id: i64) -> std::io::Result<()> {
    match fs::remove_file(cache_path(id)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn texture(data: &[u8]) -> Option<gdk::Texture> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") || data.get(16..24)? != [0, 0, 0, 100, 0, 0, 0, 100]
    {
        return None;
    }
    gdk::Texture::from_bytes(&glib::Bytes::from(data)).ok()
}

fn stage(id: i64, data: &[u8]) -> std::io::Result<tempfile::NamedTempFile> {
    let path = cache_path(id);
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(data)?;
    Ok(file)
}

#[derive(Default)]
pub struct Avatars {
    widgets: HashMap<i64, Rc<adw::Avatar>>,
}
impl Avatars {
    pub fn sync(
        &mut self,
        profiles: &[Profile],
        force: bool,
        sessions: &HashMap<i64, super::Session>,
    ) {
        let mut pending = vec![];
        self.widgets
            .retain(|id, _| profiles.iter().any(|p| p.user_id == Some(*id)));
        for p in profiles {
            let Some(id) = p.user_id else { continue };
            if matches!(sessions.get(&p.id), Some(super::Session::Removing)) {
                self.widgets.remove(&id);
                continue;
            }
            let new = !self.widgets.contains_key(&id);
            let widget = self
                .widgets
                .entry(id)
                .or_insert_with(|| Rc::new(adw::Avatar::new(30, None, true)));
            widget.set_text(Some(&p.name));
            if !new && !force {
                continue;
            }
            let path = cache_path(id);
            if new
                && let Ok(meta) = path.metadata()
                && meta.len() <= MAX_BYTES
                && let Ok(data) = fs::read(path)
                && let Some(img) = texture(&data)
            {
                widget.set_custom_image(Some(&img));
                if !force
                    && meta
                        .modified()
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age < WEEK)
                {
                    continue;
                }
            }
            pending.push((id, Rc::downgrade(widget)));
        }
        if (cfg!(test) && !force) || pending.is_empty() {
            return;
        }
        glib::spawn_future_local(async move {
            for batch in pending.chunks(100) {
                let ids = batch.iter().map(|(id, _)| *id).collect::<Vec<_>>();
                let Ok(mut links) = gio::spawn_blocking(move || roblox::headshots(&ids)).await
                else {
                    continue;
                };
                for chunk in batch.chunks(4) {
                    let jobs = chunk
                        .iter()
                        .filter_map(|(id, widget)| {
                            let url = links.remove(id)?;
                            Some((
                                *id,
                                widget,
                                gio::spawn_blocking(move || roblox::download(&url)),
                            ))
                        })
                        .collect::<Vec<_>>();
                    for (id, weak, job) in jobs {
                        if let Ok(Some(bytes)) = job.await
                            && let Some(widget) = weak.upgrade()
                            && let Some(img) = texture(&bytes)
                        {
                            widget.set_custom_image(Some(&img));
                            drop(widget);
                            if let Ok(Ok(file)) =
                                gio::spawn_blocking(move || stage(id, &bytes)).await
                                && weak.upgrade().is_some()
                            {
                                let _ = file.persist(cache_path(id));
                            }
                        }
                    }
                }
            }
        });
    }

    pub fn widget(&self, p: &Profile) -> adw::Avatar {
        let Some(widget) = p.user_id.and_then(|id| self.widgets.get(&id)) else {
            return adw::Avatar::new(30, Some(&p.name), true);
        };
        if let Some(row) = widget
            .ancestor(adw::ActionRow::static_type())
            .and_downcast::<adw::ActionRow>()
        {
            row.remove(widget.as_ref());
        }
        widget.as_ref().clone()
    }
}

#[cfg(test)]
mod tests;
