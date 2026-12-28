//! Monitor data: where each monitor is, how much of it is usable and how it is scaled.

use std::sync::atomic::AtomicBool;

/// Set when the monitors changed and have to be read again.
pub static MONITOR_UPDATE_REQUIRED: AtomicBool = AtomicBool::new(false);

/// A rectangle in physical pixels, in the coordinate space all monitors share.
///
/// The primary monitor's top-left corner is (0, 0), so positions can be negative.
#[derive(Debug)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub w: i32,
    /// Height.
    pub h: i32,
}

/// Identifies a monitor while it stays connected. Not stable: a monitor can get a different
/// ID after it is reconnected.
#[derive(Debug)]
pub struct MonitorId(pub *mut core::ffi::c_void);

/// A connected monitor.
#[derive(Debug)]
pub struct Monitor {
    /// The monitor's ID.
    pub id: MonitorId,
    /// The whole monitor.
    pub rect: Rect,
    /// The part not covered by the taskbar or other docked bars. Windows are tiled here.
    pub work_area: Rect,
    /// Effective DPI: 96 is 100% scaling, 144 is 150%.
    pub dpi: u32,
    /// The device name (for example `\\.\DISPLAY1`) as null-terminated UTF-16. Despite the
    /// field's name, this doesn't say whether the monitor is the primary one.
    pub primary_flag: [u16; 32],
}
