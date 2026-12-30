//! The error type for failed Win32 operations.

use std::fmt;

/// A Win32 operation that failed, and why.
#[derive(Debug)]
pub struct WindowsError {
    /// What was being done, worded to follow "failed to".
    step: &'static str,
    /// The underlying Win32 error.
    source: windows::core::Error,
}

impl fmt::Display for WindowsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "failed to {}, windows error: {}", self.step, self.source)
    }
}

impl std::error::Error for WindowsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// Returns a function for `map_err` that turns a Win32 error into a [`WindowsError`].
///
/// `step` says what was being done. It must read well after "failed to", which
/// [`WindowsError`] puts in front of it.
pub(crate) fn setup_error(step: &'static str) -> impl FnOnce(windows::core::Error) -> WindowsError {
    move |source| WindowsError { step, source }
}
