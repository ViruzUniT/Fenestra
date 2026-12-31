//! The window manager: owns Fenestra's state and reacts to events on the WM thread.

use fenestra_core::{Monitor, TrackedWindows, TrackingChange, WindowId};
use fenestra_platform::{
    Event,
    ShutdownReason::{self, CtrlC, Quit},
    WindowsError, get_monitors, top_level_windows, window_state,
};

/// Everything Fenestra knows about the monitors and windows.
#[derive(Debug)]
pub(crate) struct WindowManager {
    monitors: Vec<Monitor>,
    windows: TrackedWindows,
}

impl WindowManager {
    /// Starts with the given monitors and no windows.
    pub(crate) fn new(monitors: Vec<Monitor>) -> Self {
        Self {
            monitors,
            windows: TrackedWindows::default(),
        }
    }

    /// Tracks the visible windows that already exist.
    ///
    /// Install the [`WindowEventHooks`](fenestra_platform::WindowEventHooks) first: a window
    /// that changes during the listing is then corrected by its event, which the message loop
    /// handles afterwards.
    pub(crate) fn track_existing_windows(&mut self) -> Result<(), WindowsError> {
        for id in top_level_windows()? {
            self.update_window(id);
        }
        Ok(())
    }

    /// Reacts to one event. Returns a reason if Fenestra should shut down.
    pub(crate) fn handle(&mut self, event: Event) -> Option<ShutdownReason> {
        match event {
            Event::CloseRequested | Event::SessionEnding => return Some(Quit),
            Event::Interrupted => return Some(CtrlC),
            Event::DisplayChanged => self.update_monitors(),
            Event::WindowChanged(id) => self.update_window(id),
            Event::WindowDestroyed(id) => {
                if self.windows.remove_destroyed(id) {
                    tracing::debug!(window = ?id, "window destroyed and removed");
                }
            }
        }
        None
    }

    /// Reads the monitors again. Keeps the old list if that fails or finds none.
    fn update_monitors(&mut self) {
        match get_monitors() {
            Ok(new_list) if !new_list.is_empty() => {
                self.monitors = new_list;
                tracing::info!(monitors = ?self.monitors);
            }
            Ok(_) => {
                tracing::warn!("returned monitor list is empty");
            }
            Err(err) => {
                tracing::warn!(error = %err, "failed to get the monitors");
            }
        }
    }

    /// Adds or removes a window depending on whether the user can see it right now. Changes
    /// nothing if that can't be read.
    fn update_window(&mut self, id: WindowId) {
        let Some(state) = window_state(id) else {
            return;
        };
        match self.windows.update(id, state) {
            TrackingChange::Added => tracing::debug!(window = ?id, "window added"),
            TrackingChange::Removed => tracing::debug!(window = ?id, ?state, "window removed"),
            TrackingChange::Unchanged => {}
        }
    }
}
