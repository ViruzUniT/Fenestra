//! Unit tests for the translation of `WinEvents`.

use fenestra_core::WindowId;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_PARENTCHANGE, EVENT_OBJECT_REORDER, EVENT_OBJECT_SHOW,
    EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MINIMIZESTART, OBJID_CARET, OBJID_CURSOR, OBJID_WINDOW,
};

use crate::event_window::Event;
use crate::top_level_windows::event_for_win_event;

const WINDOW: HWND = HWND(std::ptr::without_provenance_mut(42));

#[test]
fn window_destruction_becomes_window_destroyed() {
    assert_eq!(
        event_for_win_event(EVENT_OBJECT_DESTROY, WINDOW, OBJID_WINDOW.0, 0),
        Some(Event::WindowDestroyed(WindowId(42)))
    );
}

#[test]
fn events_that_can_affect_visibility_become_window_changed() {
    for event in [
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_MINIMIZESTART,
        EVENT_SYSTEM_MINIMIZEEND,
        EVENT_OBJECT_SHOW,
        EVENT_OBJECT_HIDE,
        EVENT_OBJECT_LOCATIONCHANGE,
        EVENT_OBJECT_NAMECHANGE,
        EVENT_OBJECT_PARENTCHANGE,
        EVENT_OBJECT_CLOAKED,
        EVENT_OBJECT_UNCLOAKED,
    ] {
        assert_eq!(
            event_for_win_event(event, WINDOW, OBJID_WINDOW.0, 0),
            Some(Event::WindowChanged(WindowId(42))),
            "event {event:#x}"
        );
    }
}

#[test]
fn events_about_parts_of_a_window_are_ignored() {
    for event in [EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW] {
        assert_eq!(
            event_for_win_event(event, WINDOW, OBJID_CARET.0, 0),
            None,
            "event {event:#x}"
        );
        assert_eq!(
            event_for_win_event(event, WINDOW, OBJID_WINDOW.0, 1),
            None,
            "event {event:#x}"
        );
    }
}

#[test]
fn events_without_a_window_are_ignored() {
    let none = HWND::default();
    assert_eq!(
        event_for_win_event(EVENT_OBJECT_LOCATIONCHANGE, none, OBJID_CURSOR.0, 0),
        None
    );
    assert_eq!(
        event_for_win_event(EVENT_OBJECT_LOCATIONCHANGE, none, OBJID_WINDOW.0, 0),
        None
    );
}

#[test]
fn other_win_events_are_ignored() {
    assert_eq!(
        event_for_win_event(EVENT_OBJECT_REORDER, WINDOW, OBJID_WINDOW.0, 0),
        None
    );
}
