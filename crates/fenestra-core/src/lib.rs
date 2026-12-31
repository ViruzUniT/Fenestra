//! Fenestra logic (workspace etc.) comes in here

#![forbid(unsafe_code)]

pub use crate::window::{TrackedWindows, WindowId};

#[cfg(test)]
mod tests;
mod window;
pub use crate::monitor::{Monitor, MonitorId, Rect};
mod monitor;
