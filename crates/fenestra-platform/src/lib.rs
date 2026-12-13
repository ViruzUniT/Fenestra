//! All the Windows shit goes in here

use crate::error::WindowsError;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::w;

mod error;

/// Self closing windows handle on dallocation
pub struct WindowsHandle(HANDLE);

impl Drop for WindowsHandle {
    fn drop(&mut self) {
        if self.0.is_invalid() {
            return;
        }

        //SAFETY: Cant close invalid handle, check above checks if its an invalid handle
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Creates a windows mutex to ensure that the program only has one instance on the system,
/// returns a `WindowsHandle` on success: needs to be in scope until the end of the program,
/// program may be terminated if mutex couldnt be created
pub fn create_mutex() -> Result<WindowsHandle, WindowsError> {
    //SAFETY: Inputs a constant valid string and handles all error cases
    match unsafe { CreateMutexW(None, true, w!("Fenestra")) } {
        Ok(handle) => Ok(WindowsHandle(handle)),
        Err(error) => {
            if error.code() == ERROR_ALREADY_EXISTS.into() {
                Err(WindowsError::AlreadyRunning)
            } else {
                Err(WindowsError::Mutex(error))
            }
        }
    }
}
