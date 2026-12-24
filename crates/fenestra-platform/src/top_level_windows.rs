//! Finds other programs' top-level windows: the ones that already exist, and the ones that
//! are created or destroyed while Fenestra runs.

use std::fmt;
use std::marker::PhantomData;

use fenestra_core::WindowId;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            WindowsAndMessaging::{
                CHILDID_SELF, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, EnumWindows, GA_PARENT,
                GetAncestor, GetDesktopWindow, GetWindowThreadProcessId, OBJID_WINDOW,
                WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
            },
        },
    },
    core::BOOL,
};

use crate::event_window::{Event, queue_event_and_wake};

/// Why finding or watching top-level windows failed.
#[derive(Debug)]
pub enum WindowTrackingError {
    /// The existing windows could not be listed.
    Enumerate(windows::core::Error),
    /// The hook that reports created and destroyed windows could not be installed.
    Hook(windows::core::Error),
}

impl fmt::Display for WindowTrackingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WindowTrackingError::Enumerate(_) => write!(f, "failed to list top-level windows"),
            WindowTrackingError::Hook(_) => write!(f, "failed to install the window event hook"),
        }
    }
}

impl std::error::Error for WindowTrackingError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            WindowTrackingError::Enumerate(err) | WindowTrackingError::Hook(err) => Some(err),
        }
    }
}

/// Reports windows of other processes as [`Event::WindowCreated`] and
/// [`Event::WindowDestroyed`] for as long as it is alive.
///
/// Dropping it removes the hook.
#[derive(Debug)]
pub struct WindowEventHook {
    hook: HWINEVENTHOOK,
    /// Keeps the hook on the thread that installed it (`!Send`, `!Sync`): Windows calls it
    /// on that thread and only lets that thread remove it.
    _not_send: PhantomData<*const ()>,
}

impl WindowEventHook {
    /// Installs the hook. Must be called on the thread that runs
    /// [`EventWindow::run`](crate::EventWindow::run), because its message loop delivers the
    /// events.
    ///
    /// # Errors
    ///
    /// [`WindowTrackingError::Hook`] if Windows refuses to install the hook.
    pub fn new() -> Result<Self, WindowTrackingError> {
        // SAFETY: `win_event_proc` is a static function with the signature Windows expects.
        // An out-of-context hook runs in this process, so it needs no module handle.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_CREATE,
                EVENT_OBJECT_DESTROY,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if hook.is_invalid() {
            return Err(WindowTrackingError::Hook(
                windows::core::Error::from_thread(),
            ));
        }
        Ok(Self {
            hook,
            _not_send: PhantomData,
        })
    }
}

impl Drop for WindowEventHook {
    fn drop(&mut self) {
        // SAFETY: the hook was installed by `new` on this thread (`WindowEventHook` is not
        // `Send`) and is removed only here.
        if !unsafe { UnhookWinEvent(self.hook) }.as_bool() {
            tracing::warn!("failed to remove the window event hook");
        }
    }
}

/// Lists the top-level windows of all other processes.
///
/// Install the [`WindowEventHook`] first, so a window that is created or destroyed during
/// the enumeration still gets reported.
///
/// # Errors
///
/// [`WindowTrackingError::Enumerate`] if Windows can't list the windows.
pub fn top_level_windows() -> Result<Vec<WindowId>, WindowTrackingError> {
    let mut windows: Vec<WindowId> = Vec::new();
    // SAFETY: `collect_window` expects a pointer to a `Vec<WindowId>`. `windows` outlives the
    // call, which only runs the callback before it returns.
    unsafe { EnumWindows(Some(collect_window), LPARAM(&raw mut windows as isize)) }
        .map_err(WindowTrackingError::Enumerate)?;
    windows.retain(|&id| !is_own_window(id));
    Ok(windows)
}

/// Whether `id` is an existing top-level window, as opposed to a control inside another
/// window.
///
/// Compares the parent, not the owner: a dialog owned by another window is still top-level.
#[must_use]
pub fn is_top_level(id: WindowId) -> bool {
    // SAFETY: `GetAncestor` accepts any handle value and returns null if the window is gone.
    let parent = unsafe { GetAncestor(hwnd(id), GA_PARENT) };
    // SAFETY: `GetDesktopWindow` has no preconditions.
    parent == unsafe { GetDesktopWindow() }
}

/// Whether the window belongs to Fenestra itself. Checks the process instead of comparing
/// with the event window, because Windows adds helper windows of its own to every thread
/// that has a window.
fn is_own_window(id: WindowId) -> bool {
    let mut process_id = 0;
    // SAFETY: `process_id` is a valid, writable `u32` for the duration of the call. If the
    // window is gone the call fails and leaves it at 0, which is never Fenestra's id.
    unsafe { GetWindowThreadProcessId(hwnd(id), Some(&raw mut process_id)) };
    process_id == std::process::id()
}

fn hwnd(id: WindowId) -> HWND {
    HWND(id.0 as *mut _)
}

fn window_id(window: HWND) -> WindowId {
    WindowId(window.0 as isize)
}

/// Translates a `WinEvent` into an [`Event`], or `None` if it isn't about a window being
/// created or destroyed. Windows also reports parts of a window, such as its caret or menu.
pub(crate) fn event_for_win_event(
    event: u32,
    window: HWND,
    object_id: i32,
    child_id: i32,
) -> Option<Event> {
    if object_id != OBJID_WINDOW.0 || child_id != CHILDID_SELF.cast_signed() {
        return None;
    }
    match event {
        EVENT_OBJECT_CREATE => Some(Event::WindowCreated(window_id(window))),
        EVENT_OBJECT_DESTROY => Some(Event::WindowDestroyed(window_id(window))),
        _ => None,
    }
}

/// Hook callback. Like the event window's procedure, it only translates and queues, and must
/// never panic.
extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object_id: i32,
    child_id: i32,
    _thread_id: u32,
    _time: u32,
) {
    if let Some(event) = event_for_win_event(event, window, object_id, child_id) {
        queue_event_and_wake(event);
    }
}

/// Adds one enumerated window to the list `windows` points to.
///
/// # Safety
///
/// `windows` must be a pointer to a `Vec<WindowId>` that nothing else uses during the call.
unsafe extern "system" fn collect_window(window: HWND, windows: LPARAM) -> BOOL {
    // SAFETY: guaranteed by the caller, see above.
    let windows = unsafe { &mut *(windows.0 as *mut Vec<WindowId>) };
    windows.push(window_id(window));
    BOOL::from(true)
}
