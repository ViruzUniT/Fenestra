//! Monitor detection: lists the connected monitors with their work areas and DPI.

use std::collections::HashMap;

use fenestra_core::{Monitor, MonitorId, Rect};
use windows::{
    Win32::{
        Foundation::{GetLastError, LPARAM, RECT},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW},
        UI::{
            HiDpi::{
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
                SetProcessDpiAwarenessContext,
            },
            WindowsAndMessaging::MONITORINFOF_PRIMARY,
        },
    },
    core::BOOL,
};

use crate::{
    WindowsError,
    error::setup_error,
    monitor_config::{create_monitor_table, wide_to_string},
};

/// Makes this process Per-Monitor DPI Aware v2, so Windows reports real physical pixels
/// instead of scaled coordinates.
///
/// Call it once at startup, before creating any window or reading monitor data.
///
/// # Errors
///
/// [`WindowsError`] if Windows rejects the change, for example because the DPI awareness of
/// this process was already set.
pub fn set_dpi_awareness() -> Result<(), WindowsError> {
    if
    // SAFETY: the argument is a constant defined by Windows; no memory of ours is passed.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }.is_err()
    {
        // SAFETY: `GetLastError` has no preconditions and only reads this thread's last-error
        // value.
        return Err(setup_error("set dpi awareness")(unsafe {
            GetLastError().into()
        }));
    }
    Ok(())
}

/// Lists the connected monitors.
///
/// A monitor whose details can't be read, usually because it was just disconnected, is left
/// out. Call [`set_dpi_awareness`] first, otherwise the coordinates and DPI are not the real
/// ones. The returned list can be empty.
///
/// # Errors
///
/// [`WindowsError`] if Windows can't list the monitors.
pub fn get_monitors() -> Result<Vec<Monitor>, WindowsError> {
    let mut monitors = Vec::new();
    let mut monitor_ids: Vec<HMONITOR> = Vec::new();

    // SAFETY: `add_window_to_list` has the signature Windows expects and only runs during
    // this call. The `LPARAM` holds the address of `monitor_ids`, a live `Vec<HMONITOR>` that
    // outlives the call and that nothing else accesses meanwhile.
    unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(add_window_to_list),
            LPARAM(&raw mut monitor_ids as isize),
        )
    }
    .ok()
    .map_err(setup_error("list the monitors"))?;

    // Tiling works without the device paths, so a failure here doesn't lose any monitors.
    let mut device_paths = create_monitor_table().unwrap_or_else(|err| {
        tracing::warn!(error = %err, "failed to read the device paths of the monitors");
        HashMap::new()
    });

    for monitor_id in monitor_ids {
        let mut monitor_info = MONITORINFOEXW {
            ..Default::default()
        };
        monitor_info.monitorInfo.cbSize = const { struct_size::<MONITORINFOEXW>() };
        if let Err(err) =
            // SAFETY: `monitor_info` is a writable `MONITORINFOEXW` that outlives the call. The
            // pointer covers the whole struct and `cbSize` holds its size, so Windows stays inside
            // it. A stale handle only makes the call fail.
            unsafe { GetMonitorInfoW(monitor_id, (&raw mut monitor_info).cast()) }.ok()
        {
            tracing::warn!(error = %err, monitor = ?monitor_id,"failed to get info for monitor, skipping it");
            continue;
        }

        let mut x: u32 = 0;
        let mut y: u32 = 0;

        if let Err(err) =
            // SAFETY: `x` and `y` are writable `u32`s that outlive the call. A stale handle only
            // makes the call fail.
            unsafe {
                GetDpiForMonitor(monitor_id, MDT_EFFECTIVE_DPI, &raw mut x, &raw mut y)
            }
        {
            tracing::warn!(error = %err, monitor = ?monitor_id, "failed to get dpi for monitor, skipping it");
            continue;
        }

        monitors.push(Monitor {
            id: MonitorId(monitor_id.0 as isize),
            rect: RectWrapper::from(monitor_info.monitorInfo.rcMonitor).0,
            work_area: RectWrapper::from(monitor_info.monitorInfo.rcWork).0,
            dpi: x,
            is_primary: is_primary_monitor(monitor_info.monitorInfo.dwFlags),
            device_path: device_paths.remove(&wide_to_string(&monitor_info.szDevice)),
        });
    }

    Ok(monitors)
}

/// Converts a Win32 `RECT` (edges) into a [`Rect`] (position and size). A wrapper because
/// both types come from other crates, so `From` can't be implemented between them directly.
pub(crate) struct RectWrapper(pub(crate) Rect);
impl From<RECT> for RectWrapper {
    fn from(value: RECT) -> Self {
        RectWrapper(Rect {
            x: value.left,
            y: value.top,
            w: value.right - value.left,
            h: value.bottom - value.top,
        })
    }
}

/// Callback for `EnumDisplayMonitors`: adds one monitor to the list behind `lparam` and
/// returns true to continue with the next one.
///
/// # Safety
///
/// `lparam` must hold the address of a live `Vec<HMONITOR>` that nothing else accesses during
/// the call.
pub(crate) unsafe extern "system" fn add_window_to_list(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let monitors = lparam.0 as *mut Vec<HMONITOR>;
    // SAFETY: the caller guarantees that `lparam` holds the address of a live
    // `Vec<HMONITOR>` that nothing else accesses during this call.
    let monitors = unsafe { &mut *monitors };
    monitors.push(hmonitor);
    BOOL::from(true)
}

/// Size of `T` in bytes as a `u32`, for the size fields of Win32 structs such as `cbSize`.
///
/// Always call it in a `const` block: a size that doesn't fit then stops the build. Outside
/// one, the check would panic at runtime instead.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the assert above the cast rules out sizes that don't fit in a u32"
)]
pub(crate) const fn struct_size<T>() -> u32 {
    let size = size_of::<T>();
    assert!(
        size <= u32::MAX as usize,
        "The given type size is bigger than the max of u32"
    );
    size as u32
}

/// Whether the flags from `MONITORINFO::dwFlags` mark the primary monitor.
pub(crate) fn is_primary_monitor(val: u32) -> bool {
    val & MONITORINFOF_PRIMARY != 0
}
