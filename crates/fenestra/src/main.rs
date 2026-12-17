//! Fenestra's binary crate: startup, logging and shutdown of the Hyprland-inspired
//! tiling window manager for Windows.

use crate::logging::init_log;
use fenestra_platform::{Event, EventLoop, InstanceLock, InstanceLockError, ShutdownReason};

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

    // Declared after the lock so it drops first: the window and console handler go away
    // before the lock is released and before the log guard flushes the last lines.
    tracing::trace!("creating event loop");
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(err) => {
            tracing::error!(error = %err, "failed to create event loop");
            return Err(err.into());
        }
    };

    tracing::info!(version= %env!("CARGO_PKG_VERSION"), "Starting up");
    let result = event_loop.run(|event| match event {
        Event::Shutdown(reason) => shutdown(reason),
    });
    if let Err(err) = result {
        tracing::error!(error = %err, "event loop failed");
        return Err(err.into());
    }
    Ok(())
}

/// Fenestra's shutdown sequence. Runs exactly once, on the WM thread, before the event loop
/// ends. On sign-out Windows may end the process right after this returns, so all cleanup
/// belongs here.
fn shutdown(reason: ShutdownReason) {
    tracing::info!(?reason, "Fenestra shutting down");
    // TODO(#4): restore every window Fenestra has cloaked.
}
