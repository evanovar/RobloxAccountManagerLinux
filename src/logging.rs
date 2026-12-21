use std::{collections::VecDeque, fmt::Display, sync::Mutex};

pub(crate) const LIMIT: usize = 500;
static HISTORY: Mutex<History> = Mutex::new(History {
    next: 1,
    entries: VecDeque::new(),
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warning,
    Error,
    Success,
}

#[derive(Clone)]
pub(crate) struct Entry {
    pub id: u64,
    pub timestamp: String,
    pub level: Level,
    pub message: String,
}

struct History {
    next: u64,
    entries: VecDeque<Entry>,
}

fn safe_message(message: impl Display) -> String {
    let text = message.to_string().replace(['\r', '\n', '\0'], " ");
    let lower = text.to_ascii_lowercase();
    let sensitive = [
        "roblox://",
        "roblox-player:",
        "roblox.com/share",
        "roblox.com/games/",
        ".roblosecurity",
        "linkcode=",
        "accesscode=",
        "link code:",
        "authorization:",
        "auth_ticket",
        "cookie=",
        "cookie:",
        "password=",
        "password:",
    ];
    if sensitive.iter().any(|marker| lower.contains(marker)) {
        return "[Sensitive details removed]".into();
    }
    text
}

impl Level {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Info => "[INFO]",
            Self::Warning => "[WARNING]",
            Self::Error => "[ERROR]",
            Self::Success => "[SUCCESS]",
        }
    }

    pub fn log(self, message: impl Display) {
        let message = safe_message(message);
        let mut history = HISTORY.lock().unwrap_or_else(|err| err.into_inner());
        let timestamp = adw::glib::DateTime::now_local()
            .map(|now| {
                format!(
                    "[{:02}:{:02}:{:02}]",
                    now.hour(),
                    now.minute(),
                    now.second()
                )
            })
            .unwrap_or_else(|_| "[--:--:--]".into());
        let id = history.next;
        history.next += 1;
        if history.entries.len() == LIMIT {
            history.entries.pop_front();
        }
        match self {
            Self::Error | Self::Warning => eprintln!("{} {message}", self.label()),
            _ => println!("{} {message}", self.label()),
        }
        history.entries.push_back(Entry {
            id,
            timestamp,
            level: self,
            message,
        });
    }
}

pub(crate) fn since(id: u64) -> Vec<Entry> {
    let history = HISTORY.lock().unwrap_or_else(|err| err.into_inner());
    let start = history.entries.partition_point(|line| line.id <= id);
    history.entries.range(start..).cloned().collect()
}

pub(crate) fn clear() {
    HISTORY
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .entries
        .clear();
}

#[cfg(test)]
mod tests;
