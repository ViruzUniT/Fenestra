//! Error format for windows errors

use std::fmt;

/// Why setting up or running the event window failed.
#[derive(Debug)]
pub struct WindowsError {
    /// What was being set up.
    step: &'static str,
    /// The underlying Win32 error.
    source: windows::core::Error,
}

impl fmt::Display for WindowsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "failed to {}", self.step)
    }
}

impl std::error::Error for WindowsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

pub(crate) fn setup_error(step: &'static str) -> impl FnOnce(windows::core::Error) -> WindowsError {
    move |source| WindowsError { step, source }
}
