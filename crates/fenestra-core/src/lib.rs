//! Fenestra logic (workspace etc.) comes in here

#![forbid(unsafe_code)]

pub use crate::monitor::{MONITOR_UPDATE_REQUIRED, Monitor, MonitorId, Rect};
mod monitor;
