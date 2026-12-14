//! Single-instance lock: makes sure only one Fenestra runs per user session.

use std::fmt;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::w;

/// Why [`InstanceLock::acquire`] could not take the lock.
#[derive(Debug)]
pub enum InstanceLockError {
    /// Another Fenestra instance already holds the lock in this session.
    AlreadyRunning,
    /// Creating the named mutex failed for a reason other than another instance holding it.
    Mutex(windows::core::Error),
}

impl fmt::Display for InstanceLockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InstanceLockError::AlreadyRunning => write!(f, "Fenestra is already running"),
            InstanceLockError::Mutex(e) => write!(f, "could not create instance mutex: {e}"),
        }
    }
}

impl std::error::Error for InstanceLockError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            InstanceLockError::Mutex(e) => Some(e), // the underlying cause
            InstanceLockError::AlreadyRunning => None,
        }
    }
}

/// Proof that this process is the only running Fenestra instance in the session.
///
/// Holds a handle to a named mutex. The lock is released when the value is dropped,
/// or by Windows when the process exits or crashes.
#[derive(Debug)]
pub struct InstanceLock(HANDLE);

impl InstanceLock {
    /// Takes the single-instance lock.
    ///
    /// Keep the returned value alive until Fenestra shuts down: dropping it releases the
    /// lock. The caller should exit if this returns an error.
    ///
    /// # Errors
    ///
    /// - [`InstanceLockError::AlreadyRunning`] if another instance holds the lock. This
    ///   includes access being denied to the mutex, which happens when the running instance
    ///   is elevated and this one is not.
    /// - [`InstanceLockError::Mutex`] if the mutex could not be created for any other reason.
    pub fn acquire() -> Result<InstanceLock, InstanceLockError> {
        // SAFETY: the name comes from `w!`, so it is a valid, null-terminated, static wide
        // string. `None` selects the default security attributes, so no pointer can dangle.
        match unsafe { CreateMutexW(None, false, w!("Fenestra")) } {
            Ok(handle) => {
                let handle = InstanceLock(handle);

                // SAFETY: `GetLastError` has no preconditions and only reads the calling thread's last-error value
                let err = unsafe { GetLastError() };
                if err == ERROR_ALREADY_EXISTS {
                    Err(InstanceLockError::AlreadyRunning)
                } else {
                    Ok(handle)
                }
            }
            Err(err) => {
                if err.code() == ERROR_ACCESS_DENIED.into() {
                    Err(InstanceLockError::AlreadyRunning)
                } else {
                    Err(InstanceLockError::Mutex(err))
                }
            }
        }
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        if self.0.is_invalid() {
            return;
        }

        // SAFETY: the handle is valid (checked above) and owned only by this wrapper.
        // `drop` runs once, so the handle is closed exactly once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
