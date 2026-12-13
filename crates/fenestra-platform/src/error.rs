use std::fmt;

#[derive(Debug)]
pub enum WindowsError {
    AlreadyRunning,
    Mutex(windows::core::Error),
}

impl fmt::Display for WindowsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WindowsError::AlreadyRunning => write!(f, "Fenestra is already running"),
            WindowsError::Mutex(e) => write!(f, "could not create instance mutex: {e}"),
        }
    }
}

impl std::error::Error for WindowsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            WindowsError::Mutex(e) => Some(e), // the underlying cause
            _ => None,
        }
    }
}

impl From<windows::core::Error> for WindowsError {
    fn from(e: windows::core::Error) -> Self {
        WindowsError::Mutex(e)
    }
}
