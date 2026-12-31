//! Fenestra's hidden event window: a top-level window that is never shown and only
//! exists to receive messages on the WM thread.
//!
//! The window procedure never runs Fenestra's logic itself. Windows can call it in the
//! middle of other Win32 calls (sent messages are delivered whenever the thread waits on
//! Windows), so it only translates the messages Fenestra cares about into an [`Event`],
//! queues it, and returns. The message loop takes events off the queue at its top level,
//! where nothing else is running.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::fmt;
use std::marker::PhantomData;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

use fenestra_core::WindowId;
use windows::Win32::UI::WindowsAndMessaging::{SPI_SETWORKAREA, WM_SETTINGCHANGE};
use windows::{
    Win32::{
        Foundation::{GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::{Console, LibraryLoader::GetModuleHandleW},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
            KillTimer, MSG, PostMessageW, RegisterClassExW, SetTimer, TranslateMessage,
            UnregisterClassW, WM_APP, WM_CLOSE, WM_DISPLAYCHANGE, WM_ENDSESSION,
            WM_QUERYENDSESSION, WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
    core::{BOOL, PCWSTR, w},
};

use crate::WindowsError;
use crate::error::setup_error;
use crate::monitor::struct_size;

/// Window class of the hidden event window.
const CLASS_NAME: PCWSTR = w!("FenestraEventWindow");

/// Private message the console control handler posts to the event window to report
/// Ctrl+C, Ctrl+Break or a closed console. Values from `WM_APP` up are reserved for an
/// application's own messages, so nothing else sends this one.
pub(crate) const WM_FENESTRA_INTERRUPT: u32 = WM_APP + 1;

/// Private message that carries no event and only makes `GetMessageW` in
/// [`EventWindow::run`] return, so the loop drains the event queue. See [`wake_loop`].
pub(crate) const WM_FENESTRA_WAKE: u32 = WM_APP + 2;

/// Timer that stands in for [`WM_FENESTRA_WAKE`] when that message can't be posted.
const WAKE_TIMER: usize = 1;

/// Handle of the live event window, or null while there is none.
///
/// Windows runs the console control handler on a thread of its own and passes it no
/// context, so this is the only way for the handler to find the window to post to. Only
/// the handle value is shared; the window itself is still used only on the WM thread.
static EVENT_WINDOW: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

thread_local! {
    /// Events the window procedure has queued and the message loop hasn't taken yet.
    /// Thread-local because the window, its procedure and the loop all live on the WM
    /// thread, and the procedure can't be given any state of its own.
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
}

/// Something that happened that the WM thread has to react to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Something asked Fenestra to close, for example `taskkill` without `/F`.
    CloseRequested,
    /// A monitor was added or removed, or a display's resolution or work area changed.
    DisplayChanged,
    /// The user is signing out or Windows is shutting down. Windows may end the process
    /// soon after this, so cleanup can't wait.
    SessionEnding,
    /// Ctrl+C or Ctrl+Break in the console Fenestra was started from, or that console is
    /// being closed.
    Interrupted,
    /// Something about a window of another process changed that can affect whether the user
    /// sees it. It may be a control inside another window, and it may already be gone, so
    /// read its current state with [`window_state`](crate::window_state).
    WindowChanged(WindowId),
    /// A window of another process was destroyed.
    WindowDestroyed(WindowId),
}

/// The hidden event window.
///
/// A top-level window (no parent), because only top-level windows receive session messages
/// such as `WM_ENDSESSION`. It is never shown. It belongs to the thread that created it and
/// can't be sent to another thread.
///
/// Dropping it destroys the window, unregisters its class and removes the console control
/// handler.
#[derive(Debug)]
pub struct EventWindow {
    instance: HINSTANCE,
    window: HWND,
    class_registered: bool,
    ctrl_handler_installed: bool,
    /// Keeps `EventWindow` on the thread that created it (`!Send`, `!Sync`): the window's
    /// messages and the event queue belong to that thread. Explicit, so it doesn't depend on
    /// how the `windows` crate defines `HWND`.
    _not_send: PhantomData<*const ()>,
}

/// Why [`EventWindow::run`] returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownReason {
    /// The thread received a quit message, or the event handler asked to stop.
    Quit,
    /// Ctrl+C or Ctrl+Break in the console Fenestra was started from, or that console
    /// was closed.
    CtrlC,
}

impl fmt::Display for ShutdownReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            ShutdownReason::Quit => write!(f, "Quit"),
            ShutdownReason::CtrlC => write!(f, "CtrlC"),
        }
    }
}

impl EventWindow {
    /// Registers the window class, creates the hidden window and installs the console
    /// control handler.
    ///
    /// # Errors
    ///
    /// [`WindowsError`] if getting the module handle, registering the class, creating
    /// the window or installing the console control handler fails, for example because an
    /// event window already exists in this process. Everything set up so far is undone.
    pub fn new() -> Result<Self, WindowsError> {
        // From here on, `Drop` undoes whatever has been set up if a later step fails.
        let mut event_window = Self {
            instance: HINSTANCE::default(),
            window: HWND::default(),
            class_registered: false,
            ctrl_handler_installed: false,
            _not_send: PhantomData,
        };

        // SAFETY: `None` asks for the handle of the current executable, which stays loaded
        // for the life of the process; no pointer is passed.
        let module =
            unsafe { GetModuleHandleW(None) }.map_err(setup_error("get the module handle"))?;
        event_window.instance = HINSTANCE::from(module);

        let wnd_class = WNDCLASSEXW {
            cbSize: const { struct_size::<WNDCLASSEXW>() },
            lpfnWndProc: Some(window_proc),
            hInstance: event_window.instance,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        // SAFETY: `wnd_class` is a fully initialized `WNDCLASSEXW` on the stack that outlives
        // the call, `cbSize` matches its size, and `CLASS_NAME` is a static wide string.
        if unsafe { RegisterClassExW(&raw const wnd_class) } == 0 {
            return Err(setup_error("register the event window class")(
                windows::core::Error::from_thread(),
            ));
        }
        event_window.class_registered = true;

        // SAFETY: the class was registered above with this instance; both strings are
        // static wide strings. Without WS_VISIBLE the window is never shown.
        event_window.window = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS_NAME,
                w!("Fenestra"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(event_window.instance),
                None,
            )
        }
        .map_err(setup_error("create the event window"))?;
        EVENT_WINDOW.store(event_window.window.0, Ordering::Release);

        tracing::trace!("setting ctrl handler");
        // SAFETY: `ctrl_handler` is a static function with the signature Windows expects, and it never panics.
        unsafe { Console::SetConsoleCtrlHandler(Some(ctrl_handler), true) }
            .map_err(setup_error("install the ctrl handler"))?;
        tracing::debug!("ctrl handler is set");
        event_window.ctrl_handler_installed = true;

        Ok(event_window)
    }

    /// Runs the message loop on this thread until `handler` returns a [`ShutdownReason`] or
    /// the thread receives a quit message, then drops the window and returns why the loop
    /// ended.
    ///
    /// `handler` receives every [`Event`], one at a time and in the order they happened.
    /// It is only ever called from this loop, never from inside a Windows callback, so it
    /// never runs nested inside itself.
    ///
    /// Must be called on the thread that created the window, which `EventWindow` not
    /// being `Send` already guarantees.
    ///
    /// # Errors
    ///
    /// [`WindowsError`] if reading the message queue fails.
    pub fn run<F: FnMut(Event) -> Option<ShutdownReason>>(
        self,
        mut handler: F,
    ) -> Result<ShutdownReason, WindowsError> {
        let mut msg = MSG {
            ..Default::default()
        };

        loop {
            // `GetMessageW` returns 0 for WM_QUIT and -1 on failure; both end the loop
            // instead of spinning on an error.
            // SAFETY: `msg` is a valid, writable `MSG` on the stack. The filter is `None`, not
            // this window: WM_QUIT is a thread message without a window, so a window filter
            // would never receive it and the loop would never end.
            let res = unsafe { GetMessageW(&raw mut msg, None, 0, 0) }.0;
            if res < 0 {
                break;
            }
            if res == 0 {
                return Ok(ShutdownReason::Quit);
            }

            // SAFETY: `msg` was just filled in by `GetMessageW`.
            // The return value only says whether a character message was generated, which
            // Fenestra doesn't need.
            let _ = unsafe { TranslateMessage(&raw const msg) };
            // SAFETY: as above; for our window this calls `window_proc`.
            unsafe { DispatchMessageW(&raw const msg) };
            // Also takes events queued while `handler` itself was running.
            while let Some(event) = next_event() {
                if let Some(reason) = handler(event) {
                    return Ok(reason);
                }
            }
        }
        // SAFETY: `GetLastError` has no preconditions and only reads this thread's
        // last-error value, which the failed `GetMessageW` just set; nothing ran in between.
        Err(setup_error("read the message queue")(unsafe {
            GetLastError().into()
        }))
    }
}

impl Drop for EventWindow {
    fn drop(&mut self) {
        // Cleared before the window is destroyed, so the console control handler stops
        // posting to it first. Only if it still holds this window's handle: a value whose
        // `new` failed must not erase the handle of another, live event window. A mismatch
        // is that normal case, not an error, so the result is ignored.
        let _ = EVENT_WINDOW.compare_exchange(
            self.window.0,
            ptr::null_mut(),
            Ordering::Release,
            Ordering::Relaxed,
        );

        if !self.window.is_invalid() {
            // SAFETY: the window was created by this value on this thread (`EventWindow` is
            // not `Send`) and is destroyed only here.
            let _ = unsafe { DestroyWindow(self.window) };
        }
        if self.class_registered {
            // SAFETY: the class was registered in `new` with this instance, and its only
            // window was destroyed above.
            let _ = unsafe { UnregisterClassW(CLASS_NAME, Some(self.instance)) };
        }

        if self.ctrl_handler_installed {
            // SAFETY: `ctrl_handler` is the same static function `new` registered, and the
            // flag above says it is still registered. No memory is passed.
            let res = unsafe { Console::SetConsoleCtrlHandler(Some(ctrl_handler), false) }
                .map_err(setup_error("remove the console control handler"));
            if let Err(err) = res {
                tracing::error!(error=%err, "failed to remove the console control handler");
            }
        }
    }
}

/// Translates a window message into an [`Event`], or `None` if Fenestra doesn't react to it.
pub(crate) fn event_for_message(message: u32, wparam: WPARAM) -> Option<Event> {
    match message {
        WM_CLOSE => Some(Event::CloseRequested),
        WM_DISPLAYCHANGE => Some(Event::DisplayChanged),
        WM_SETTINGCHANGE if wparam.0 == SPI_SETWORKAREA.0 as usize => Some(Event::DisplayChanged),
        // `wparam` is 0 when the session end was cancelled.
        WM_ENDSESSION if wparam.0 != 0 => Some(Event::SessionEnding),
        WM_FENESTRA_INTERRUPT => Some(Event::Interrupted),
        _ => None,
    }
}

/// Adds an event to the end of this thread's queue. Returns whether the queue was empty
/// before.
///
/// Leaves out an [`Event::WindowChanged`] that is already waiting, because handling it reads
/// the window's state at that time anyway. Dragging a window would otherwise fill the queue.
pub(crate) fn queue_event(event: Event) -> bool {
    // Neither call can fail in practice: the queue is only borrowed for a push or a pop,
    // with no Win32 call in between that could re-enter, and the window procedure doesn't
    // run during thread teardown. Both are still checked, because a panic here would
    // abort the process.
    EVENTS
        .try_with(|events| {
            let Ok(mut events) = events.try_borrow_mut() else {
                return false;
            };
            if is_already_queued(&events, event) {
                return false;
            }
            events.push_back(event);
            events.len() == 1
        })
        .unwrap_or(false)
}

/// Whether `event` is a window change that is already waiting in `events`.
///
/// Only looks back to the window's destruction: a change after that is about a new window
/// with the same ID, and handling it earlier would let the destruction remove the new window.
fn is_already_queued(events: &VecDeque<Event>, event: Event) -> bool {
    let Event::WindowChanged(id) = event else {
        return false;
    };
    events
        .iter()
        .rev()
        .take_while(|&&queued| queued != Event::WindowDestroyed(id))
        .any(|&queued| queued == event)
}

/// Adds an event to this thread's queue from a callback that Windows runs inside
/// `GetMessageW`, and makes the loop pick it up.
///
/// Only the first event in the queue needs a wake-up, because the loop then takes all of
/// them. One per event could fill the message queue if the WM thread falls behind.
pub(crate) fn queue_event_and_wake(event: Event) {
    let window = EVENT_WINDOW.load(Ordering::Acquire);
    // Without an event window there is no loop to handle the event. Queuing it anyway would
    // leave an event without a wake-up, and later ones rely on the first having had one.
    if !window.is_null() && queue_event(event) {
        wake_loop(HWND(window));
    }
}

/// Takes the oldest event off this thread's queue.
pub(crate) fn next_event() -> Option<Event> {
    EVENTS
        .try_with(|events| events.try_borrow_mut().ok()?.pop_front())
        .ok()
        .flatten()
}

/// Window procedure of the hidden event window.
///
/// Only translates and queues: it never runs Fenestra's logic, because Windows can call it
/// while that logic is in the middle of a Win32 call. Must never panic, since unwinding
/// into Windows aborts the process.
///
/// # Safety
///
/// Only Windows may call this, as the window procedure of the class registered in
/// [`EventWindow::new`], on the thread that owns the window, with the arguments of a
/// message for that window. They are passed on unchanged to `DefWindowProcW`, which relies
/// on them being genuine.
unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Allow the session to end; Fenestra cleans up on WM_ENDSESSION.
    if message == WM_QUERYENDSESSION {
        return LRESULT(1);
    }
    // `GetMessageW` returned to deliver this, so the loop is awake and drains the queue next.
    if message == WM_TIMER && wparam.0 == WAKE_TIMER {
        // SAFETY: `window` is the live event window that set this timer.
        let _ = unsafe { KillTimer(Some(window), WAKE_TIMER) };
        return LRESULT(0);
    }
    if let Some(event) = event_for_message(message, wparam) {
        // TODO(#4): WM_ENDSESSION can't wait in the queue, because Windows may end the
        // process as soon as this returns. Restore all cloaked windows right here.
        queue_event(event);
        wake_loop(window);
        // Every message translated above is handled by returning 0. For WM_CLOSE this also
        // keeps `DefWindowProcW` from destroying the window behind `EventWindow`'s back.
        return LRESULT(0);
    }
    // SAFETY: forwards the unchanged arguments Windows passed to this procedure.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Makes `GetMessageW` in [`EventWindow::run`] return, so the loop drains the event queue.
///
/// Needed because sent messages such as `WM_DISPLAYCHANGE` and `WM_ENDSESSION`, as well as
/// `WinEvent` callbacks, are handled inside `GetMessageW`, which only returns for posted
/// messages. Waking after a posted message as well is harmless: the loop just finds the
/// queue already empty.
fn wake_loop(window: HWND) {
    // SAFETY: `PostMessageW` only queues a message for `window`, this thread's event
    // window; no memory of ours is passed.
    let posted = unsafe { PostMessageW(Some(window), WM_FENESTRA_WAKE, WPARAM(0), LPARAM(0)) };
    if let Err(error) = posted {
        tracing::warn!(%error, "failed to wake the event loop; retrying with a timer");
        // A timer still works when the message queue is full, because Windows only creates
        // its message once the loop asks for one.
        // SAFETY: `window` is this thread's event window; no callback is passed.
        if unsafe { SetTimer(Some(window), WAKE_TIMER, 0, None) } == 0 {
            let error = windows::core::Error::from_thread();
            tracing::error!(%error, "failed to set the wake timer; queued events wait for the next message");
        }
    }
}

/// Console control handler: turns Ctrl+C, Ctrl+Break and a closing console into
/// [`Event::Interrupted`] by posting a message to the event window.
///
/// Windows calls it on a thread of its own, so it must not touch the event window's state
/// and only posts to the handle in [`EVENT_WINDOW`].
extern "system" fn ctrl_handler(fdw_ctrl_type: u32) -> BOOL {
    match fdw_ctrl_type {
        Console::CTRL_C_EVENT
        | Console::CTRL_CLOSE_EVENT
        | Console::CTRL_BREAK_EVENT
        | Console::CTRL_LOGOFF_EVENT
        | Console::CTRL_SHUTDOWN_EVENT => {
            let window = EVENT_WINDOW.load(Ordering::Acquire);
            if window.is_null() {
                // The window is already gone, so Fenestra is shutting down anyway. Report
                // the event as handled so Windows doesn't kill the process mid-cleanup.
                return BOOL::from(true);
            }
            // TODO(#4): for CTRL_CLOSE_EVENT Windows ends the process as soon as this
            // returns, so this has to wait until the WM thread has restored all windows.
            // SAFETY: `PostMessageW` only queues the message and touches no memory of
            // ours. If the window was destroyed after the load above, the handle is stale
            // and the call fails with an error instead of reaching another window.
            if let Err(error) = unsafe {
                PostMessageW(
                    Some(HWND(window)),
                    WM_FENESTRA_INTERRUPT,
                    WPARAM(0),
                    LPARAM(0),
                )
            } {
                tracing::error!(%error, "failed to post the console control event to the event window");
            }
            BOOL::from(true)
        }

        _ => BOOL::from(false),
    }
}
