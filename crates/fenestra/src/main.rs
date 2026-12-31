//! Fenestra's binary crate: startup, logging and shutdown of the Hyprland-inspired
//! tiling window manager for Windows.

use std::error::Error;

use crate::logging::init_log;
use fenestra_core::{Monitor, TrackedWindows};
use fenestra_platform::{
    Event, EventWindow, InstanceLock, InstanceLockError,
    ShutdownReason::{self, CtrlC, Quit},
    WindowEventHook, WindowTrackingError, get_monitors, is_top_level, set_dpi_awareness,
    top_level_windows,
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
        tracing::error!(error = %err, "failed to set the dpi awareness");
        return Err(err.into());
    }

    // Declared after the lock so it drops first: the window goes away before the lock is
    // released.
    tracing::trace!("creating event window");
    let event_window = match EventWindow::new() {
        Ok(event_window) => event_window,
        Err(err) => {
            tracing::error!(error = &err as &dyn Error, "failed to create event window");
            return Err(err.into());
        }
    };

    let mut monitors = match get_monitors() {
        Ok(monitors) => monitors,
        Err(err) => {
            tracing::error!(error = %err, "failed to get the monitors");
            return Err(err.into());
        }
    };

    if monitors.is_empty() {
        tracing::warn!("no monitors detected");
    } else {
        tracing::info!(monitors = ?monitors);
    }

    tracing::info!(version= %env!("CARGO_PKG_VERSION"), "Starting up");

    let (_window_event_hook, mut windows) = match start_window_tracking() {
        Ok(tracking) => tracking,
        Err(err) => {
            tracing::error!(
                error = &err as &dyn Error,
                "failed to start window tracking"
            );
            return Err(err.into());
        }
    };
    let shutdown_reason =
        event_window.run(|event| window_handler(event, &mut monitors, &mut windows));
    if let Err(err) = shutdown_reason {
        tracing::error!(error = &err as &dyn Error, "event loop failed");
        return Err(err.into());
    } else if let Ok(reason) = shutdown_reason {
        tracing::info!("Shutting down: {reason}");
    }

    Ok(())
}

/// Starts watching for new and destroyed windows and collects the ones that already exist.
fn start_window_tracking() -> Result<(WindowEventHook, TrackedWindows), WindowTrackingError> {
    // The hook comes first: a window that appears or disappears during the enumeration is
    // then corrected by its event, which the message loop handles afterwards.
    let hook = WindowEventHook::new()?;
    let mut windows = TrackedWindows::default();
    let existing = top_level_windows()?;
    tracing::info!(count = existing.len(), "tracking existing windows");
    for id in existing {
        windows.add(id);
    }
    Ok((hook, windows))
}

fn window_handler(
    event: Event,
    monitors: &mut Vec<Monitor>,
    windows: &mut TrackedWindows,
) -> Option<ShutdownReason> {
    match event {
        Event::CloseRequested | Event::SessionEnding => Some(Quit),
        Event::Interrupted => Some(CtrlC),
        Event::DisplayChanged => {
            match get_monitors() {
                Ok(new_list) if !new_list.is_empty() => {
                    *monitors = new_list;
                    tracing::info!(monitors = ?monitors);
                }
                Ok(_) => {
                    tracing::warn!("returned monitor list is empty");
                }
                Err(err) => {
                    tracing::warn!(error = %err, "failed to get the monitors");
                }
            }
            None
        }
        Event::WindowCreated(id) => {
            if is_top_level(id) && windows.add(id) {
                tracing::debug!(window = ?id, "window added");
            }
            None
        }
        Event::WindowDestroyed(id) => {
            if windows.remove(id) {
                tracing::debug!(window = ?id, "window removed");
            }
            None
        }
    }
}
