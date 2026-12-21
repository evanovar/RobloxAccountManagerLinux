use super::{Level, Nightcap, Session, Ui};
use crate::{
    nightcap::{self, Destination, Event},
    roblox,
};
use adw::{gio, glib};
use anyhow::Result;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

struct LaunchReport {
    subject: String,
    total: usize,
    completed: Cell<usize>,
    started: Cell<usize>,
}

impl LaunchReport {
    fn begin(targets: &[(i64, Option<i64>)], destination: &Destination) -> Self {
        let total = targets.len();
        let ids = targets
            .iter()
            .map(|(id, _)| id.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let subject = if total == 1 {
            format!("profile {ids}")
        } else {
            format!("{total} profiles ({ids})")
        };
        Level::Info.log(format!("Launching {subject}.."));
        if targets.iter().all(|(_, user)| user.is_none()) {
            Level::Info.log("Opening sign-in");
        } else {
            Level::Info.log(destination.log_target());
        }
        Self {
            subject,
            total,
            completed: Cell::new(0),
            started: Cell::new(0),
        }
    }

    fn record(&self, started: bool) {
        self.started.set(self.started.get() + usize::from(started));
        self.completed.set(self.completed.get() + 1);
        if self.total == 1 || self.completed.get() != self.total {
            return;
        }
        let count = self.started.get();
        let level = if count == self.total {
            Level::Success
        } else if count == 0 {
            Level::Error
        } else {
            Level::Warning
        };
        level.log(format!(
            "Launch complete for {}. {count} started, {} failed.",
            self.subject,
            self.total - count
        ));
    }
}

impl Session {
    fn request_stop(&mut self) -> Result<()> {
        if let Self::Running(process, _) = self {
            nightcap::stop(&mut process.child)?;
            if let Self::Running(process, _) = std::mem::replace(self, Self::Starting) {
                *self = Self::Stopping(process);
            }
        }
        Ok(())
    }
}

impl Ui {
    pub(super) fn toggle_session(self: &Rc<Self>, id: i64, user: Option<i64>) -> Result<()> {
        let mut sessions = self.sessions.borrow_mut();
        if let Some(session) = sessions.get_mut(&id) {
            session.request_stop()?;
        } else {
            drop(sessions);
            let destination = if user.is_some() {
                self.join.destination()?
            } else {
                Destination::Home
            };
            return self.start_sessions(vec![(id, user)], destination);
        }
        drop(sessions);
        self.refresh();
        Ok(())
    }

    pub(super) fn stop_profiles(self: &Rc<Self>, ids: impl IntoIterator<Item = i64>) -> Result<()> {
        let mut sessions = self.sessions.borrow_mut();
        let mut stopped = 0;
        let mut errors = Vec::new();
        let mut skipped = 0;
        for id in ids {
            if let Some(session @ Session::Running(_, Some(_))) = sessions.get_mut(&id) {
                match session.request_stop() {
                    Ok(()) => stopped += 1,
                    Err(error) => errors.push(format!("Could not stop profile {id}. {error}")),
                }
            } else {
                skipped += 1;
            }
        }
        drop(sessions);
        if skipped > 0 {
            Level::Warning.log(format!("Skipped {skipped} profiles without running games."));
        }
        if stopped > 0 {
            self.refresh();
        }
        anyhow::ensure!(errors.is_empty(), "{}", errors.join("\n"));
        anyhow::ensure!(stopped > 0, "No running profiles to stop.");
        Ok(())
    }

    pub(super) fn stop_group(self: &Rc<Self>, group: i64) -> Result<()> {
        let members = self.db.members(group)?;
        Level::Info.log(format!(
            "Stop group {group} requested for {} profiles.",
            members.len()
        ));
        self.stop_profiles(members)
    }

    pub(super) fn launch_profiles(
        self: &Rc<Self>,
        ids: &[i64],
        destination: Destination,
    ) -> Result<()> {
        let mut targets = Vec::new();
        for profile in self.db.list()?.into_iter().filter(|p| ids.contains(&p.id)) {
            let id = profile.id;
            if self.sessions.borrow().contains_key(&id) {
                Level::Warning.log(format!(
                    "Skipped profile {id}. A session is already active."
                ));
            } else if profile.user_id.is_none() {
                Level::Warning.log(format!("Skipped profile {id}. Sign in first."));
            } else {
                targets.push((id, profile.user_id));
            }
        }
        anyhow::ensure!(
            !targets.is_empty(),
            "No signed-in profiles are available to launch."
        );
        let skipped = ids.len() - targets.len();
        self.start_sessions(targets, destination)?;
        if skipped > 0 {
            self.notify(
                Level::Warning,
                &format!("Skipped {skipped} busy or unlinked profiles."),
            );
        }
        Ok(())
    }

    fn start_sessions(
        self: &Rc<Self>,
        targets: Vec<(i64, Option<i64>)>,
        destination: Destination,
    ) -> Result<()> {
        let runtime = self.runtime()?;
        let report = Rc::new(LaunchReport::begin(&targets, &destination));
        for &(id, _) in &targets {
            self.sessions.borrow_mut().insert(id, Session::Starting);
        }
        if !self.monitoring.replace(true) {
            self.monitor_sessions();
        }
        self.refresh();
        let ui = self.clone();
        glib::spawn_future_local(async move {
            let uri = match gio::spawn_blocking(move || destination.uri())
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Destination lookup failed.")))
            {
                Ok(uri) => uri,
                Err(error) => {
                    for (id, _) in targets {
                        ui.sessions.borrow_mut().remove(&id);
                    }
                    ui.error(&format!(
                        "Could not resolve destination for {}. {error}",
                        report.subject
                    ));
                    ui.refresh();
                    return;
                }
            };

            // limit simultaneous startup work for large groups
            let workers = targets.len().min(3);
            let queue = Rc::new(RefCell::new(targets.into_iter()));
            for _ in 0..workers {
                let queue = queue.clone();
                let report = report.clone();
                let ui = ui.clone();
                let runtime = runtime.clone();
                let uri = uri.clone();
                glib::spawn_future_local(async move {
                    loop {
                        let Some((id, user)) = queue.borrow_mut().next() else {
                            break;
                        };
                        let started = ui.launch_one(id, user, runtime.clone(), uri.clone()).await;
                        report.record(started);
                    }
                });
            }
        });
        Ok(())
    }

    async fn launch_one(
        self: &Rc<Self>,
        id: i64,
        user: Option<i64>,
        runtime: Nightcap,
        uri: Option<String>,
    ) -> bool {
        let root = self.db.directory(id);
        let result =
            gio::spawn_blocking(move || runtime.launch(&root, uri.as_deref(), user.is_none()))
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Launch worker failed.")));
        let started = result.is_ok();
        match result {
            Ok(process) => {
                Level::Success.log(format!("Profile {id} successfully started"));
                self.sessions
                    .borrow_mut()
                    .insert(id, Session::Running(process, user));
            }
            Err(error) => {
                self.sessions.borrow_mut().remove(&id);
                self.error(&format!("Profile {id} failed to launch. {error:#}"));
            }
        }
        self.refresh();
        started
    }

    fn monitor_sessions(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(500), move || {
            let Some(ui) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            ui.poll();
            if ui.sessions.borrow().is_empty() {
                ui.monitoring.set(false);
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    fn link(self: &Rc<Self>, id: i64, user: i64) {
        if let Err(e) = self.db.link(id, user) {
            self.error(&format!("Could not link profile {id}. {e}"));
            return;
        }
        self.notify(
            Level::Success,
            &format!("Roblox user {user} linked to profile {id}."),
        );
        if cfg!(test) {
            return;
        }
        let ui = self.clone();
        glib::spawn_future_local(async move {
            if let Ok(Some(name)) = gio::spawn_blocking(move || roblox::username(user)).await {
                if let Err(e) = ui.db.set_username(id, user, &name) {
                    ui.error(&e.to_string())
                }
                ui.refresh();
            } else {
                Level::Warning.log(format!(
                    "Username lookup failed for profile {id}. Keeping its current name."
                ));
            }
        });
    }

    fn poll(self: &Rc<Self>) {
        let mut sessions = self.sessions.borrow_mut();
        let count = sessions.len();
        let mut changed = false;
        sessions.retain(|&id, session| {
            if let Session::Running(process, expected) = session
                && let Ok(event) = process.events.try_recv()
            {
                let finish = match (event, *expected) {
                    (Event::User(actual), None) => {
                        self.link(id, actual);
                        true
                    }
                    (Event::User(actual), Some(uid)) if uid != actual => {
                        self.error(&format!(
                            "Profile {id} reported a different Roblox account. Closing the client."
                        ));
                        true
                    }
                    (Event::Guest, _) => {
                        self.notify(
                            Level::Warning,
                            &format!("Profile {id} has no signed-in account. Sign in again."),
                        );
                        true
                    }
                    (Event::User(_), Some(_)) => false,
                };
                if finish {
                    match session.request_stop() {
                        Ok(()) => changed = true,
                        Err(error) => self.error(&error.to_string()),
                    }
                }
            }
            let stopping = matches!(session, Session::Stopping(_));
            let child = match session {
                Session::Starting | Session::Removing => return true,
                Session::Running(p, _) | Session::Stopping(p) => &mut p.child,
            };
            match child.try_wait() {
                Ok(None) => true,
                Ok(Some(status)) => {
                    if !stopping && !status.success() {
                        self.error(&format!("Profile {id} closed unexpectedly with {status}"));
                    } else {
                        Level::Info.log(format!("Profile {id} stopped with {status}"));
                    }
                    false
                }
                Err(e) => {
                    self.error(&e.to_string());
                    true
                }
            }
        });
        if count > sessions.len() {
            self.optimize_storage();
        }
        if changed || count != sessions.len() {
            drop(sessions);
            self.refresh()
        }
    }
}
