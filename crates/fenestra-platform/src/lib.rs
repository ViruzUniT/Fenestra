//! Fenestra's platform layer: every Win32 call and all `unsafe` code live here,
//! behind safe wrappers that the rest of Fenestra uses.

pub use crate::instance_lock::{InstanceLock, InstanceLockError};
mod instance_lock;
