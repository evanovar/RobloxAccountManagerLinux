pub mod appimage;
pub mod memory;

use adw::glib;
use std::{env, process::Command, sync::OnceLock};

static MANAGER_RENDERER: OnceLock<()> = OnceLock::new();

// configure GTK before starting any worker threads
pub fn configure_renderer() {
    if env::var_os("GSK_RENDERER").is_none() && glib::setenv("GSK_RENDERER", "cairo", false).is_ok()
    {
        let _ = MANAGER_RENDERER.set(());
    }
}

pub fn restore_renderer(cmd: &mut Command) {
    if MANAGER_RENDERER.get().is_some() {
        cmd.env_remove("GSK_RENDERER");
    }
}
