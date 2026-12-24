//! Handles monitor stuff

use fenestra_core::{Monitor, MonitorId, Rect};
use windows::{
    Win32::{
        Foundation::{GetLastError, LPARAM, RECT, WIN32_ERROR},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW},
        UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
            SetProcessDpiAwarenessContext,
        },
    },
    core::BOOL,
};

use crate::{WindowsError, error::setup_error};

/// Sets the dpi awareness of the current process to get the real coords
/// # Errors
/// Fails if the context could not be set
pub fn set_dpi_awareness() -> Result<(), WindowsError> {
    if
    //SAFETY: claude
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }.is_err()
    {
        //SAFETY: claude
        return Err(setup_error("set dpi awareness")(unsafe {
            GetLastError().into()
        }));
    }
    Ok(())
}

/// Claude
pub fn get_monitors() -> Result<Vec<Monitor>, WindowsError> {
    let mut monitors = Vec::new();
    let mut monitor_ids: Vec<HMONITOR> = Vec::new();

    //SAFETY: claude
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(add_window_to_list),
            LPARAM(&raw mut monitor_ids as isize),
        )
    };

    for monitor_id in monitor_ids {
        let mut monitor_info = MONITORINFOEXW {
            ..Default::default()
        };
        monitor_info.monitorInfo.cbSize =
            u32::try_from(size_of::<MONITORINFOEXW>()).unwrap_or(u32::MAX);
        //SAFETY: claude
        if !unsafe { GetMonitorInfoW(monitor_id, (&raw mut monitor_info).cast()).into() } {
            return Err(setup_error("get info for monitor: {monitor_id}")(
                WIN32_ERROR(0).into(),
            ));
        }

        let mut x: u32 = 0;
        let mut y: u32 = 0;

        if let Err(err) =
            //SAFETY: claude
            unsafe {
                GetDpiForMonitor(monitor_id, MDT_EFFECTIVE_DPI, &raw mut x, &raw mut y)
            }
        {
            return Err(setup_error("get dpi for monitor {monitor_id}")(err));
        }

        monitors.push(Monitor {
            id: MonitorId(monitor_id.0),
            rect: RectWrapper::from(monitor_info.monitorInfo.rcMonitor).0,
            work_area: RectWrapper::from(monitor_info.monitorInfo.rcWork).0,
            dpi: x,                              //TODO
            primary_flag: monitor_info.szDevice, //TODO
        });
    }

    Ok(monitors)
}

struct RectWrapper(Rect);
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

unsafe extern "system" fn add_window_to_list(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let monitors = lparam.0 as *mut Vec<HMONITOR>;
    //SAFETY: claude
    let monitors = unsafe { &mut *monitors };
    monitors.push(hmonitor);
    BOOL::from(true)
}
