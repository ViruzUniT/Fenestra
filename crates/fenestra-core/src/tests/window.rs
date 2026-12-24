//! Unit tests for the set of tracked windows.

use crate::window::{TrackedWindows, WindowId};

const WINDOW: WindowId = WindowId(1);

#[test]
fn adding_a_window_twice_tracks_it_once() {
    let mut windows = TrackedWindows::default();
    assert!(windows.add(WINDOW));
    assert!(!windows.add(WINDOW));

    assert!(windows.remove(WINDOW));
    assert!(!windows.remove(WINDOW));
}

#[test]
fn removing_an_unknown_window_leaves_others_tracked() {
    let mut windows = TrackedWindows::default();
    windows.add(WINDOW);

    assert!(!windows.remove(WindowId(2)));
    assert!(windows.remove(WINDOW));
}

#[test]
fn reused_id_is_tracked_again_after_removal() {
    let mut windows = TrackedWindows::default();
    windows.add(WINDOW);
    windows.remove(WINDOW);

    assert!(windows.add(WINDOW));
    assert!(windows.remove(WINDOW));
}
