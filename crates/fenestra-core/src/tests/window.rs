//! Unit tests for the set of tracked windows.

use crate::window::{TrackedWindows, TrackingChange, WindowId, WindowState};

const WINDOW: WindowId = WindowId(1);
const OTHER: WindowId = WindowId(2);

/// A set that tracks only `WINDOW`.
fn tracking_window() -> TrackedWindows {
    let mut windows = TrackedWindows::default();
    windows.update(WINDOW, WindowState::Visible);
    windows
}

#[test]
fn window_reported_twice_is_added_once() {
    let mut windows = TrackedWindows::default();
    assert_eq!(
        windows.update(WINDOW, WindowState::Visible),
        TrackingChange::Added
    );
    assert_eq!(
        windows.update(WINDOW, WindowState::Visible),
        TrackingChange::Unchanged
    );
}

#[test]
fn window_the_user_cannot_see_is_not_added() {
    for state in [
        WindowState::NotTopLevel,
        WindowState::Hidden,
        WindowState::Minimized,
        WindowState::Cloaked,
    ] {
        let mut windows = TrackedWindows::default();
        assert_eq!(
            windows.update(WINDOW, state),
            TrackingChange::Unchanged,
            "{state:?}"
        );
    }
}

#[test]
fn window_leaves_when_no_longer_visible_and_returns_when_visible_again() {
    for state in [
        WindowState::NotTopLevel,
        WindowState::Hidden,
        WindowState::Minimized,
        WindowState::Cloaked,
    ] {
        let mut windows = tracking_window();
        assert_eq!(
            windows.update(WINDOW, state),
            TrackingChange::Removed,
            "{state:?}"
        );
        assert_eq!(
            windows.update(WINDOW, WindowState::Visible),
            TrackingChange::Added,
            "{state:?}"
        );
    }
}

#[test]
fn removing_a_window_leaves_others_tracked() {
    let mut windows = tracking_window();
    windows.update(OTHER, WindowState::Visible);

    assert_eq!(
        windows.update(OTHER, WindowState::Hidden),
        TrackingChange::Removed
    );
    assert!(windows.remove_destroyed(WINDOW));
}

#[test]
fn destroyed_window_is_removed_once() {
    let mut windows = tracking_window();
    assert!(!windows.remove_destroyed(OTHER));
    assert!(windows.remove_destroyed(WINDOW));
    assert!(!windows.remove_destroyed(WINDOW));
}

#[test]
fn window_cloaked_by_fenestra_stays_tracked() {
    let mut windows = tracking_window();
    windows.mark_cloaked(WINDOW);
    assert_eq!(
        windows.update(WINDOW, WindowState::Cloaked),
        TrackingChange::Unchanged
    );
    assert!(windows.remove_destroyed(WINDOW));
}

#[test]
fn window_cloaked_by_fenestra_still_leaves_when_hidden() {
    let mut windows = tracking_window();
    windows.mark_cloaked(WINDOW);
    assert_eq!(
        windows.update(WINDOW, WindowState::Hidden),
        TrackingChange::Removed
    );
}

#[test]
fn window_cloaked_by_windows_after_fenestra_uncloaked_it_leaves() {
    let mut windows = tracking_window();
    windows.mark_cloaked(WINDOW);
    windows.mark_uncloaked(WINDOW);
    assert_eq!(
        windows.update(WINDOW, WindowState::Cloaked),
        TrackingChange::Removed
    );
}

#[test]
fn reused_id_does_not_inherit_the_cloak_record() {
    let mut windows = tracking_window();
    windows.mark_cloaked(WINDOW);
    windows.remove_destroyed(WINDOW);
    assert_eq!(
        windows.update(WINDOW, WindowState::Cloaked),
        TrackingChange::Unchanged
    );
}
