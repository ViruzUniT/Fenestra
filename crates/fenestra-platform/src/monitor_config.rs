//! Monitor identities: finds the device path of each connected monitor.
//!
//! Handles (`HMONITOR`) and device names (`\\.\DISPLAY1`) can change when a monitor is
//! reconnected. The device path normally stays the same, so it can be used to recognize a
//! monitor again.
//!
//! Windows describes the display setup as "paths": connections from a source (a desktop area,
//! known by its device name) to a target (the physical monitor, known by its device path).

use std::collections::HashMap;

use windows::Win32::{
    Devices::Display::{
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
        DISPLAYCONFIG_PATH_SOURCE_INFO, DISPLAYCONFIG_PATH_TARGET_INFO,
        DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
        QueryDisplayConfig,
    },
    Foundation::{ERROR_INSUFFICIENT_BUFFER, WIN32_ERROR},
};

use crate::{WindowsError, error::setup_error, monitor::struct_size};

/// How often to read the display setup again if it changes while it is being read.
const MAX_QUERY_ATTEMPTS: usize = 3;

/// Maps the device name of each connected monitor (`\\.\DISPLAY1`) to its device path.
///
/// A monitor whose names can't be read is left out. If several monitors mirror each other,
/// they share one device name and the first one is used.
///
/// # Errors
///
/// [`WindowsError`] if the display setup can't be read.
pub(crate) fn create_monitor_table() -> Result<HashMap<String, String>, WindowsError> {
    let mut table = HashMap::new();
    for path in active_paths()? {
        let names = device_name(&path.sourceInfo)
            .and_then(|name| Ok((name, device_path(&path.targetInfo)?)));
        match names {
            Ok((name, device_path)) if !device_path.is_empty() => {
                table.entry(name).or_insert(device_path);
            }
            Ok((name, _)) => tracing::warn!(name, "monitor has no device path"),
            Err(err) => tracing::warn!(error = %err, "failed to read the names of a monitor"),
        }
    }
    Ok(table)
}

/// Reads all connections that are currently in use.
fn active_paths() -> Result<Vec<DISPLAYCONFIG_PATH_INFO>, WindowsError> {
    for _ in 0..MAX_QUERY_ATTEMPTS {
        let mut path_count: u32 = 0;
        let mut mode_count: u32 = 0;
        // SAFETY: both pointers are to writable `u32`s that outlive the call.
        unsafe {
            GetDisplayConfigBufferSizes(
                QDC_ONLY_ACTIVE_PATHS,
                &raw mut path_count,
                &raw mut mode_count,
            )
        }
        .ok()
        .map_err(setup_error("get the size of the display setup"))?;

        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        // Not used, but Windows requires the buffer.
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        // SAFETY: both buffers are initialized, outlive the call and hold exactly as many
        // elements as the counts say, so Windows stays inside them. The counts are writable
        // `u32`s that outlive the call.
        let result = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &raw mut path_count,
                paths.as_mut_ptr(),
                &raw mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        // The setup grew between the two calls, for example because a monitor was connected.
        if result == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        result.ok().map_err(setup_error("read the display setup"))?;

        // Windows has set the count to the number of paths it really wrote.
        paths.truncate(path_count as usize);
        return Ok(paths);
    }
    Err(setup_error("read the display setup, it kept changing")(
        ERROR_INSUFFICIENT_BUFFER.into(),
    ))
}

/// Reads the device name (`\\.\DISPLAY1`) of a path's source.
fn device_name(source: &DISPLAYCONFIG_PATH_SOURCE_INFO) -> windows::core::Result<String> {
    let mut request = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: const { struct_size::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() },
            adapterId: source.adapterId,
            id: source.id,
        },
        ..Default::default()
    };
    // SAFETY: `request` is a writable struct that outlives the call and starts with the header.
    // The pointer covers the whole struct, and the header holds its size and matching type, so
    // Windows stays inside it.
    let code = unsafe { DisplayConfigGetDeviceInfo((&raw mut request).cast()) };
    WIN32_ERROR(code.cast_unsigned()).ok()?;
    Ok(wide_to_string(&request.viewGdiDeviceName))
}

/// Reads the device path of a path's target. Can be empty.
fn device_path(target: &DISPLAYCONFIG_PATH_TARGET_INFO) -> windows::core::Result<String> {
    let mut request = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: const { struct_size::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() },
            adapterId: target.adapterId,
            id: target.id,
        },
        ..Default::default()
    };
    // SAFETY: `request` is a writable struct that outlives the call and starts with the header.
    // The pointer covers the whole struct, and the header holds its size and matching type, so
    // Windows stays inside it.
    let code = unsafe { DisplayConfigGetDeviceInfo((&raw mut request).cast()) };
    WIN32_ERROR(code.cast_unsigned()).ok()?;
    Ok(wide_to_string(&request.monitorDevicePath))
}

/// Converts a fixed-size UTF-16 buffer from Windows into a `String`, up to the first 0.
pub(crate) fn wide_to_string(buffer: &[u16]) -> String {
    let text: Vec<u16> = buffer.iter().copied().take_while(|&c| c != 0).collect();
    String::from_utf16_lossy(&text)
}
