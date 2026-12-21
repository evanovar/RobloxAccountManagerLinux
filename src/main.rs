use evanovar_ram::{logging::Level, platform, storage};

use adw::glib;

fn main() -> glib::ExitCode {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--optimize-storage")
    {
        let profiles = glib::user_data_dir().join("evanovar-ram/profiles");
        return match storage::optimize(&profiles) {
            Ok(stats) => {
                Level::Success.log(format!(
                    "Shared {} game files and released {} bytes including caches",
                    stats.files, stats.bytes
                ));
                glib::ExitCode::SUCCESS
            }
            Err(e) => {
                Level::Error.log(format!("Storage optimization failed. {e:#}"));
                glib::ExitCode::FAILURE
            }
        };
    }
    let _loader_cache = platform::appimage::configure();
    platform::configure_renderer();
    evanovar_ram::run()
}
