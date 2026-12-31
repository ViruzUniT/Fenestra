//! Unit tests of this crate, one file per module in `tests/`. They live inside the crate
//! (not in Cargo's `crates/fenestra-platform/tests/`) so they can reach `pub(crate)` items
//! without making them part of the public API.

mod event_window;
mod monitor;
mod monitor_config;
mod top_level_windows;
