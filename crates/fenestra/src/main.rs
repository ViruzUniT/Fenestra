//! Fenestra's binary crate: The best window manager on Windows (hyprland inspired)

use crate::logging::init_log;
use fenestra_platform::create_mutex;

mod logging;

fn main() -> Result<(), Box<dyn std::error::Error + Sync + Send>> {
    let _guard = init_log()?;

    tracing::trace!("Creating panic hook");
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        tracing::error!(panic = %info, %backtrace, "fenestra panicked");
        default_hook(info);
    }));

    tracing::trace!("creating mutex for program");
    let _mutex_handle = create_mutex()?;

    tracing::info!(version= %env!("CARGO_PKG_VERSION"), "Starting up");
    tracing::info!("Shutting down");
    Ok(())
}
