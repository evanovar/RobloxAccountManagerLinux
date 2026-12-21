mod cache;
mod files;
mod payloads;
mod profiles;

pub use cache::prepare as prepare_cache;
pub use cache::{compact, patches};
pub use files::{ensure_private_dir, profile_dirs};
pub use payloads::seed;
pub use profiles::{Profile, Store};

use anyhow::Result;
use std::path::Path;

static MAINTENANCE: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn optimize(profiles: &Path) -> Result<payloads::Savings> {
    let _guard = MAINTENANCE.lock().unwrap_or_else(|err| err.into_inner());
    let mut savings = payloads::optimize(profiles)?;
    savings.bytes += cache::compact(profiles)?;
    Ok(savings)
}
