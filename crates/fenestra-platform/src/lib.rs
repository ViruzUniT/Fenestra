//! Fenestra's platform layer: every Win32 call and all `unsafe` code live here,
//! behind safe wrappers that the rest of Fenestra uses.

pub use crate::event_window::{Event, EventWindow, EventWindowError, ShutdownReason};
pub use crate::instance_lock::{InstanceLock, InstanceLockError};
pub use crate::top_level_windows::{
    WindowEventHook, WindowTrackingError, is_top_level, top_level_windows,
};

mod event_window;
mod instance_lock;
#[cfg(test)]
mod tests;
mod top_level_windows;
