//! Monitor data: where each monitor is, how much of it is usable and how it is scaled.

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
/// ID after it is reconnected. See [`Monitor::device_path`] for that.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MonitorId(pub isize);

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
    /// Whether this is the primary monitor, the one whose top-left corner is (0, 0).
    pub is_primary: bool,
    /// The monitor's device path, which normally stays the same when it is reconnected. Use it
    /// to recognize the monitor again. `None` if Windows didn't provide one.
    pub device_path: Option<String>,
}
