//! Window identity and the set of windows Fenestra works with.

use std::collections::HashSet;

/// Identifies a window. Holds the value of its Win32 handle, which Windows may give to a
/// new window once this one is destroyed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub isize);

/// What a window currently looks like to the user. If several apply, the first one counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowState {
    /// It is inside another window, or it no longer exists.
    NotTopLevel,
    /// It is hidden, for example because its app closed to the tray.
    Hidden,
    /// It is minimized.
    Minimized,
    /// It exists and runs but isn't drawn, no matter who cloaked it.
    Cloaked,
    /// The user can see it, unless other windows cover it.
    Visible,
}

/// What [`TrackedWindows::update`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrackingChange {
    /// The window is now tracked and wasn't before.
    Added,
    /// The window was tracked and no longer is.
    Removed,
    /// Nothing changed.
    Unchanged,
}

/// The visible top-level windows, plus those Fenestra itself cloaked.
///
/// The same window can be reported any number of times, for example by the listing at startup
/// and by an event. Repeats change nothing.
#[derive(Debug, Default)]
pub struct TrackedWindows {
    tracked: HashSet<WindowId>,
    /// Windows that Fenestra cloaked, for example because their workspace is hidden. Windows'
    /// own cloak reason can't tell these apart from the ones it cloaked itself.
    cloaked_by_fenestra: HashSet<WindowId>,
}

impl TrackedWindows {
    /// Adds or removes a window depending on its current state.
    pub fn update(&mut self, id: WindowId, state: WindowState) -> TrackingChange {
        let track = match state {
            WindowState::Visible => true,
            WindowState::Cloaked => self.cloaked_by_fenestra.contains(&id),
            WindowState::NotTopLevel | WindowState::Hidden | WindowState::Minimized => false,
        };
        if track {
            if self.tracked.insert(id) {
                return TrackingChange::Added;
            }
        } else if self.tracked.remove(&id) {
            return TrackingChange::Removed;
        }
        TrackingChange::Unchanged
    }

    /// Forgets a destroyed window, including that Fenestra cloaked it, because Windows may
    /// reuse its ID. Returns `false` if it wasn't tracked.
    pub fn remove_destroyed(&mut self, id: WindowId) -> bool {
        self.cloaked_by_fenestra.remove(&id);
        self.tracked.remove(&id)
    }

    /// Records that Fenestra cloaks this window, so it stays tracked. Call it before cloaking.
    pub fn mark_cloaked(&mut self, id: WindowId) {
        self.cloaked_by_fenestra.insert(id);
    }

    /// Records that Fenestra no longer cloaks this window. Call it after uncloaking.
    pub fn mark_uncloaked(&mut self, id: WindowId) {
        self.cloaked_by_fenestra.remove(&id);
    }
}
