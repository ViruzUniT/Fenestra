//! Fenestra's binary crate: startup, logging and shutdown of the Hyprland-inspired
//! tiling window manager for Windows.

use crate::logging::init_log;
use fenestra_core::MONITOR_UPDATE_REQUIRED;
use fenestra_platform::{
    Event, EventWindow, InstanceLock, InstanceLockError,
    ShutdownReason::{self, CtrlC, Quit},
    get_monitors, set_dpi_awareness,
};

mod logging;

fn main() -> Result<(), Box<dyn std::error::Error + Sync + Send>> {
    let _guard = init_log()?;

    tracing::trace!("Creating panic hook");
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        tracing::error!(panic = %info, %backtrace, "Fenestra panicked");
        default_hook(info);
    }));

    tracing::trace!("creating mutex for program");
    let _instance_lock = match InstanceLock::acquire() {
        Ok(handle) => handle,
        Err(InstanceLockError::AlreadyRunning) => {
            tracing::info!("program already running");
            return Ok(());
        }
        Err(err @ InstanceLockError::Mutex(_)) => {
            tracing::error!(error=%err,"failed to acquire instance lock");
            return Err(err.into());
        }
    };

    tracing::trace!("setting the dpi awareness");
    if let Err(err) = set_dpi_awareness() {
        tracing::error!(error = %err, "failed to create event window");
        return Err(err.into());
    }

    let monitors = match get_monitors() {
        Ok(monitors) => monitors,
        Err(err) => {
            tracing::error!(error = %err, "failed to get the monitors");
            return Err(err.into());
        }
    };

    // Declared after the lock so it drops first: the window goes away before the lock is
    // released.
    tracing::trace!("creating event window");
    let event_window = match EventWindow::new() {
        Ok(event_window) => event_window,
        Err(err) => {
            tracing::error!(error = %err, "failed to create event window");
            return Err(err.into());
        }
    };
    tracing::info!(version= %env!("CARGO_PKG_VERSION"), "Starting up");
    let shutdown_reason = event_window.run(monitors, window_handler);
    if let Err(err) = shutdown_reason {
        tracing::error!(error = %err,"event loop failed");
        return Err(err.into());
    } else if let Ok(reason) = shutdown_reason {
        tracing::info!("Shutting down: {reason}");
    }

    Ok(())
}

fn window_handler(event: Event) -> Option<ShutdownReason> {
    match event {
        Event::CloseRequested | Event::SessionEnding => Some(Quit),
        Event::Interrupted => Some(CtrlC),
        Event::DisplayChanged => {
            MONITOR_UPDATE_REQUIRED.store(true, std::sync::atomic::Ordering::Relaxed);
            None
        }
    }
}
