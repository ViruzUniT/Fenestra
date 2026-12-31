//! Fenestra's platform layer: every Win32 call and all `unsafe` code live here,
//! behind safe wrappers that the rest of Fenestra uses.

pub use crate::error::WindowsError;
pub use crate::event_window::{Event, EventWindow, ShutdownReason};
pub use crate::instance_lock::{InstanceLock, InstanceLockError};
pub use crate::monitor::{get_monitors, set_dpi_awareness};
pub use crate::top_level_windows::{
    WindowEventHook, WindowTrackingError, is_top_level, top_level_windows,
};

mod error;
mod event_window;
mod instance_lock;
mod monitor;
mod monitor_config;

#[cfg(test)]
mod tests;
mod top_level_windows;
