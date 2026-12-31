//! Fenestra logic (workspace etc.) comes in here

#![forbid(unsafe_code)]

pub use crate::monitor::{Monitor, MonitorId, Rect};
pub use crate::window::{TrackedWindows, TrackingChange, WindowId, WindowState};

mod monitor;
#[cfg(test)]
mod tests;
mod window;
