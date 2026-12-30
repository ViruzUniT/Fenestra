//! Unit tests for the parts of monitor detection that don't need real monitors.

use std::ptr;

use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{HDC, HMONITOR};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

use crate::monitor::{RectWrapper, add_window_to_list, is_primary_monitor};

/// Converts a Win32 rect and returns the result as `(x, y, w, h)`.
fn convert(left: i32, top: i32, right: i32, bottom: i32) -> (i32, i32, i32, i32) {
    let rect = RectWrapper::from(RECT {
        left,
        top,
        right,
        bottom,
    })
    .0;
    (rect.x, rect.y, rect.w, rect.h)
}

#[test]
fn rect_at_origin_keeps_its_size() {
    assert_eq!(convert(0, 0, 1920, 1080), (0, 0, 1920, 1080));
}

#[test]
fn rect_right_of_primary_has_width_not_right_edge() {
    assert_eq!(convert(1920, 200, 4480, 1640), (1920, 200, 2560, 1440));
}

#[test]
fn rect_left_of_and_above_primary_keeps_negative_position() {
    assert_eq!(convert(-2560, -1440, 0, 0), (-2560, -1440, 2560, 1440));
}

#[test]
fn rect_spanning_the_origin_has_positive_size() {
    assert_eq!(convert(-100, -50, 300, 250), (-100, -50, 400, 300));
}

#[test]
fn enum_callback_collects_every_monitor_in_order_and_continues() {
    // Made-up handles: the callback only stores them and never passes them to Windows.
    let first = HMONITOR(ptr::without_provenance_mut(1));
    let second = HMONITOR(ptr::without_provenance_mut(2));
    let mut monitors: Vec<HMONITOR> = Vec::new();
    let lparam = LPARAM(&raw mut monitors as isize);

    for monitor in [first, second] {
        // SAFETY: `lparam` holds the address of `monitors`, a live `Vec<HMONITOR>` that
        // nothing else accesses during the call. The callback ignores the other arguments.
        let keep_going =
            unsafe { add_window_to_list(monitor, HDC::default(), ptr::null_mut(), lparam) };
        assert!(keep_going.as_bool());
    }

    assert_eq!(monitors, [first, second]);
}

#[test]
fn is_monitor_primary() {
    assert!(is_primary_monitor(MONITORINFOF_PRIMARY));
}
#[test]
fn is_monitor_not_primary() {
    assert!(!is_primary_monitor(0));
}
