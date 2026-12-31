//! Unit tests for the event window's message translation and event queue.

use fenestra_core::WindowId;
use windows::Win32::Foundation::WPARAM;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_SETMOUSESPEED, SPI_SETWORKAREA, WM_CLOSE, WM_DISPLAYCHANGE, WM_ENDSESSION,
    WM_QUERYENDSESSION, WM_SETTINGCHANGE,
};

use crate::event_window::{
    Event, WM_FENESTRA_INTERRUPT, WM_FENESTRA_WAKE, event_for_message, next_event, queue_event,
};

#[test]
fn interrupt_message_becomes_interrupted() {
    assert_eq!(
        event_for_message(WM_FENESTRA_INTERRUPT, WPARAM(0)),
        Some(Event::Interrupted)
    );
}

#[test]
fn wake_message_carries_no_event() {
    assert_eq!(event_for_message(WM_FENESTRA_WAKE, WPARAM(0)), None);
}

#[test]
fn close_message_becomes_close_requested() {
    assert_eq!(
        event_for_message(WM_CLOSE, WPARAM(0)),
        Some(Event::CloseRequested)
    );
}

#[test]
fn display_change_becomes_display_changed() {
    assert_eq!(
        event_for_message(WM_DISPLAYCHANGE, WPARAM(0)),
        Some(Event::DisplayChanged)
    );
}

#[test]
fn work_area_change_becomes_display_changed() {
    assert_eq!(
        event_for_message(WM_SETTINGCHANGE, WPARAM(SPI_SETWORKAREA.0 as usize)),
        Some(Event::DisplayChanged)
    );
}

#[test]
fn unrelated_setting_changes_are_ignored() {
    assert_eq!(event_for_message(WM_SETTINGCHANGE, WPARAM(0)), None);
    assert_eq!(
        event_for_message(WM_SETTINGCHANGE, WPARAM(SPI_SETMOUSESPEED.0 as usize)),
        None
    );
}

#[test]
fn session_end_becomes_session_ending() {
    assert_eq!(
        event_for_message(WM_ENDSESSION, WPARAM(1)),
        Some(Event::SessionEnding)
    );
}

#[test]
fn cancelled_session_end_is_ignored() {
    assert_eq!(event_for_message(WM_ENDSESSION, WPARAM(0)), None);
}

#[test]
fn query_end_session_and_unknown_messages_are_ignored() {
    assert_eq!(event_for_message(WM_QUERYENDSESSION, WPARAM(0)), None);
    assert_eq!(event_for_message(0x7FFF, WPARAM(0)), None);
}

#[test]
fn only_an_event_added_to_an_empty_queue_is_reported_as_first() {
    assert!(queue_event(Event::DisplayChanged));
    assert!(!queue_event(Event::DisplayChanged));

    while next_event().is_some() {}
    assert!(queue_event(Event::DisplayChanged));
}

#[test]
fn queued_events_come_out_in_order() {
    queue_event(Event::DisplayChanged);
    queue_event(Event::CloseRequested);
    assert_eq!(next_event(), Some(Event::DisplayChanged));
    assert_eq!(next_event(), Some(Event::CloseRequested));
    assert_eq!(next_event(), None);
}

#[test]
fn repeated_window_change_is_queued_once() {
    let first = Event::WindowChanged(WindowId(1));
    let second = Event::WindowChanged(WindowId(2));
    assert!(queue_event(first));
    for event in [second, first, second] {
        assert!(!queue_event(event));
    }

    assert_eq!(next_event(), Some(first));
    assert_eq!(next_event(), Some(second));
    assert_eq!(next_event(), None);
}

#[test]
fn window_change_after_its_destruction_is_kept() {
    let changed = Event::WindowChanged(WindowId(1));
    let destroyed = Event::WindowDestroyed(WindowId(1));
    for event in [changed, destroyed, changed, changed] {
        queue_event(event);
    }

    assert_eq!(next_event(), Some(changed));
    assert_eq!(next_event(), Some(destroyed));
    assert_eq!(next_event(), Some(changed));
    assert_eq!(next_event(), None);
}
