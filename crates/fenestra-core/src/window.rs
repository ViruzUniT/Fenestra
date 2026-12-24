//! Window identity and the set of windows Fenestra knows about.

use std::collections::HashSet;

/// Identifies a window. Holds the value of its Win32 handle, which Windows may give to a
/// new window once this one is destroyed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub isize);

/// The top-level windows that currently exist.
///
/// Windows that already existed at startup can be reported twice, once by the initial
/// enumeration and once by an event, so adding a known window or removing an unknown one is
/// normal and changes nothing.
#[derive(Debug, Default)]
pub struct TrackedWindows(HashSet<WindowId>);

impl TrackedWindows {
    /// Starts tracking a window. Returns `false` if it was already tracked.
    pub fn add(&mut self, id: WindowId) -> bool {
        self.0.insert(id)
    }

    /// Stops tracking a window. Returns `false` if it wasn't tracked.
    pub fn remove(&mut self, id: WindowId) -> bool {
        self.0.remove(&id)
    }
}
