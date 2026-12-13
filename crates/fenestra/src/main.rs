//! Fenestra's binary crate: The best window manager on Windows (hyprland inspired)

use crate::logging::init_log;

mod logging;

fn main() -> Result<(), Box<dyn std::error::Error + Sync + Send>> {
    let _guard = init_log()?;
    tracing::error!("ay man");
    tracing::warn!("ay man");
    tracing::debug!("dbd");
    tracing::info!("Fuck yeah");
    tracing::trace!("Trace");
    Ok(())
}
