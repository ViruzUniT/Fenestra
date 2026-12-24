//! Unit tests for the translation of `WinEvents`.

use fenestra_core::WindowId;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW, OBJID_CARET, OBJID_WINDOW,
};

use crate::event_window::Event;
use crate::top_level_windows::event_for_win_event;

const WINDOW: HWND = HWND(std::ptr::without_provenance_mut(42));

#[test]
fn window_creation_becomes_window_created() {
    assert_eq!(
        event_for_win_event(EVENT_OBJECT_CREATE, WINDOW, OBJID_WINDOW.0, 0),
        Some(Event::WindowCreated(WindowId(42)))
    );
}

#[test]
fn window_destruction_becomes_window_destroyed() {
    assert_eq!(
        event_for_win_event(EVENT_OBJECT_DESTROY, WINDOW, OBJID_WINDOW.0, 0),
        Some(Event::WindowDestroyed(WindowId(42)))
    );
}

#[test]
fn events_about_parts_of_a_window_are_ignored() {
    assert_eq!(
        event_for_win_event(EVENT_OBJECT_DESTROY, WINDOW, OBJID_CARET.0, 0),
        None
    );
    assert_eq!(
        event_for_win_event(EVENT_OBJECT_DESTROY, WINDOW, OBJID_WINDOW.0, 1),
        None
    );
}

#[test]
fn other_win_events_are_ignored() {
    assert_eq!(
        event_for_win_event(EVENT_OBJECT_SHOW, WINDOW, OBJID_WINDOW.0, 0),
        None
    );
}
