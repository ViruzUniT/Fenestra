//! Finds other programs' top-level windows, reads whether the user can see them, and reports
//! when that may have changed.

use std::marker::PhantomData;

use fenestra_core::{WindowId, WindowState};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            WindowsAndMessaging::{
                CHILDID_SELF, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE,
                EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_PARENTCHANGE,
                EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, EnumWindows, GA_PARENT,
                GetAncestor, GetDesktopWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
                OBJID_WINDOW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
            },
        },
    },
    core::BOOL,
};

use crate::error::{WindowsError, setup_error};
use crate::event_window::{Event, queue_event_and_wake};
use crate::monitor::struct_size;

/// First and last event of each hook. A hook receives everything in between as well, so each
/// range covers only events Fenestra wants.
const HOOKED_EVENTS: [(u32, u32); 6] = [
    (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
    (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
    // Destroy, show and hide.
    (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
    (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE),
    (EVENT_OBJECT_PARENTCHANGE, EVENT_OBJECT_PARENTCHANGE),
    (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
];

/// Reports windows of other processes as [`Event::WindowChanged`] and
/// [`Event::WindowDestroyed`] for as long as it is alive.
///
/// Dropping it removes the hooks.
#[derive(Debug)]
pub struct WindowEventHooks {
    _hooks: Vec<WinEventHook>,
}

impl WindowEventHooks {
    /// Installs the hooks. Must be called on the thread that runs
    /// [`EventWindow::run`](crate::EventWindow::run), because its message loop delivers the
    /// events.
    ///
    /// # Errors
    ///
    /// [`WindowsError`] if Windows refuses to install one of the hooks. Those already
    /// installed are removed again.
    pub fn new() -> Result<Self, WindowsError> {
        let hooks = HOOKED_EVENTS
            .into_iter()
            .map(|(first, last)| WinEventHook::new(first, last))
            .collect::<Result<_, _>>()?;
        Ok(Self { _hooks: hooks })
    }
}

/// One installed hook, removed on drop.
#[derive(Debug)]
struct WinEventHook {
    handle: HWINEVENTHOOK,
    /// Keeps the hook on the thread that installed it (`!Send`, `!Sync`): Windows calls it
    /// on that thread and only lets that thread remove it.
    _not_send: PhantomData<*const ()>,
}

impl WinEventHook {
    /// Hooks all events from `first` to `last`.
    fn new(first: u32, last: u32) -> Result<Self, WindowsError> {
        // SAFETY: `win_event_proc` is a static function with the signature Windows expects.
        // An out-of-context hook runs in this process, so it needs no module handle.
        let handle = unsafe {
            SetWinEventHook(
                first,
                last,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if handle.is_invalid() {
            return Err(setup_error("install a window event hook")(
                windows::core::Error::from_thread(),
            ));
        }
        Ok(Self {
            handle,
            _not_send: PhantomData,
        })
    }
}

impl Drop for WinEventHook {
    fn drop(&mut self) {
        // SAFETY: the hook was installed by `new` on this thread (`WinEventHook` is not
        // `Send`) and is removed only here.
        if !unsafe { UnhookWinEvent(self.handle) }.as_bool() {
            tracing::warn!("failed to remove a window event hook");
        }
    }
}

/// Lists the top-level windows of all other processes, including those the user can't see.
/// [`window_state`] tells them apart.
///
/// Install the [`WindowEventHooks`] first, so a window that changes during the enumeration
/// still gets reported.
///
/// # Errors
///
/// [`WindowsError`] if Windows can't list the windows.
pub fn top_level_windows() -> Result<Vec<WindowId>, WindowsError> {
    let mut windows: Vec<WindowId> = Vec::new();
    // SAFETY: `collect_window` expects a pointer to a `Vec<WindowId>`. `windows` outlives the
    // call, which only runs the callback before it returns.
    unsafe { EnumWindows(Some(collect_window), LPARAM(&raw mut windows as isize)) }
        .map_err(setup_error("list the top-level windows"))?;
    windows.retain(|&id| !is_own_window(id));
    Ok(windows)
}

/// Reads the current state of a window. One that no longer exists is
/// [`WindowState::NotTopLevel`]. `None` if the window exists but its state can't be read, so
/// the caller can keep what it knew before.
#[must_use]
pub fn window_state(id: WindowId) -> Option<WindowState> {
    if !is_top_level(id) {
        return Some(WindowState::NotTopLevel);
    }
    // SAFETY: `IsWindowVisible` accepts any handle value and returns false if the window is
    // gone.
    if !unsafe { IsWindowVisible(hwnd(id)) }.as_bool() {
        return Some(WindowState::Hidden);
    }
    // SAFETY: `IsIconic` accepts any handle value and returns false if the window is gone.
    if unsafe { IsIconic(hwnd(id)) }.as_bool() {
        return Some(WindowState::Minimized);
    }
    match is_cloaked(id) {
        Ok(true) => Some(WindowState::Cloaked),
        Ok(false) => Some(WindowState::Visible),
        // Normal: the window was destroyed after the checks above.
        Err(_) if !is_top_level(id) => Some(WindowState::NotTopLevel),
        Err(error) => {
            tracing::debug!(window = ?id, %error, "failed to read whether the window is cloaked");
            None
        }
    }
}

/// Whether `id` is an existing top-level window, as opposed to a control inside another
/// window.
///
/// Compares the parent, not the owner: a dialog owned by another window is still top-level.
fn is_top_level(id: WindowId) -> bool {
    // SAFETY: `GetAncestor` accepts any handle value and returns null if the window is gone.
    let parent = unsafe { GetAncestor(hwnd(id), GA_PARENT) };
    // SAFETY: `GetDesktopWindow` has no preconditions.
    !parent.is_invalid() && parent == unsafe { GetDesktopWindow() }
}

/// Whether anyone cloaked the window: Windows, its own app or Fenestra.
fn is_cloaked(id: WindowId) -> windows::core::Result<bool> {
    let mut reason: u32 = 0;
    // SAFETY: `reason` is a writable `u32` that outlives the call, which is what
    // `DWMWA_CLOAKED` writes, and the size passed is its size. A stale handle only makes the
    // call fail.
    unsafe {
        DwmGetWindowAttribute(
            hwnd(id),
            DWMWA_CLOAKED,
            (&raw mut reason).cast(),
            const { struct_size::<u32>() },
        )
    }?;
    Ok(reason != 0)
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

/// Translates a `WinEvent` into an [`Event`], or `None` if Fenestra doesn't react to it.
/// Windows also reports things that aren't windows, such as the mouse pointer, the text
/// cursor or a menu.
pub(crate) fn event_for_win_event(
    event: u32,
    window: HWND,
    object_id: i32,
    child_id: i32,
) -> Option<Event> {
    if window.is_invalid() || object_id != OBJID_WINDOW.0 || child_id != CHILDID_SELF.cast_signed()
    {
        return None;
    }
    match event {
        EVENT_OBJECT_DESTROY => Some(Event::WindowDestroyed(window_id(window))),
        EVENT_SYSTEM_FOREGROUND
        | EVENT_SYSTEM_MINIMIZESTART
        | EVENT_SYSTEM_MINIMIZEEND
        | EVENT_OBJECT_SHOW
        | EVENT_OBJECT_HIDE
        | EVENT_OBJECT_LOCATIONCHANGE
        | EVENT_OBJECT_NAMECHANGE
        | EVENT_OBJECT_PARENTCHANGE
        | EVENT_OBJECT_CLOAKED
        | EVENT_OBJECT_UNCLOAKED => Some(Event::WindowChanged(window_id(window))),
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
