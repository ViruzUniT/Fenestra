//! The WM thread's event loop: a hidden window, its message loop, and the signals that
//! shut Fenestra down (Ctrl+C, closing the console, signing out or shutting down Windows).
//!
//! Every shutdown signal ends up as one [`Event::Shutdown`] delivered to the handler given
//! to [`EventLoop::run`], exactly once, on the thread that created the loop.

use std::cell::Cell;
use std::ffi::c_void;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{NonNull, null_mut};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Console::{
    CTRL_BREAK_EVENT, CTRL_C_EVENT, CTRL_CLOSE_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT,
    SetConsoleCtrlHandler,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, ResetEvent, SetEvent, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG,
    PostMessageW, PostQuitMessage, RegisterClassExW, TranslateMessage, UnregisterClassW, WM_APP,
    WM_CLOSE, WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, w};

/// Window class of the hidden event window.
const CLASS_NAME: PCWSTR = w!("FenestraEventLoop");

/// Posted by the console control handler to the hidden window; `WPARAM` carries the
/// [`ShutdownReason`] (see [`ShutdownReason::to_wparam`]).
const WM_FENESTRA_SHUTDOWN: u32 = WM_APP + 1;

/// How long the console control handler keeps the process alive after the console window
/// was closed, waiting for the shutdown sequence. Windows kills the process about 5 seconds
/// after the close, so this stays below that.
const CONSOLE_CLOSE_WAIT_MS: u32 = 4_000;

/// Only one event loop may exist per process: the console handler and the shutdown state
/// below are process-wide.
static LOOP_EXISTS: AtomicBool = AtomicBool::new(false);

/// The hidden window the console control handler posts to; null while no loop exists.
static SHUTDOWN_TARGET: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// Manual-reset event set once the shutdown sequence has finished. Created on first use and
/// intentionally never closed: the console handler thread may still be waiting on it while
/// the loop is being dropped, and closing it then could hand the handle value to an
/// unrelated object.
static SHUTDOWN_DONE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

type Handler<'a> = dyn FnMut(Event) + 'a;

thread_local! {
    /// The handler of the [`EventLoop::run`] call active on this thread. Taken out while it
    /// runs, so a message dispatched from inside the handler can't call it a second time.
    static HANDLER: Cell<Option<NonNull<Handler<'static>>>> = const { Cell::new(None) };
    /// Set once shutdown has begun, so it only happens once.
    static SHUTDOWN_REASON: Cell<Option<ShutdownReason>> = const { Cell::new(None) };
}

/// Why Fenestra is shutting down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownReason {
    /// Ctrl+C or Ctrl+Break in the console Fenestra was started from.
    CtrlC,
    /// The console window Fenestra was started from was closed.
    ConsoleClosed,
    /// The user is signing out or Windows is shutting down.
    SessionEnding,
    /// Another program asked Fenestra to close (for example `taskkill` without `/F`), or
    /// the WM thread received a quit message that Fenestra didn't send itself.
    Requested,
    /// The message loop failed; see the error [`EventLoop::run`] returns.
    EventLoopFailed,
}

impl ShutdownReason {
    /// Maps a console control event (`CTRL_*_EVENT`) to a shutdown reason.
    fn from_console_event(ctrl_type: u32) -> Option<Self> {
        match ctrl_type {
            CTRL_C_EVENT | CTRL_BREAK_EVENT => Some(Self::CtrlC),
            CTRL_CLOSE_EVENT => Some(Self::ConsoleClosed),
            CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT => Some(Self::SessionEnding),
            _ => None,
        }
    }

    /// Whether Windows ends the process as soon as the console handler returns, so the
    /// handler has to wait for the shutdown sequence.
    fn ends_process_after_handler(self) -> bool {
        matches!(self, Self::ConsoleClosed | Self::SessionEnding)
    }

    /// Encodes the reason for the `WPARAM` of [`WM_FENESTRA_SHUTDOWN`].
    fn to_wparam(self) -> usize {
        match self {
            Self::CtrlC => 1,
            Self::ConsoleClosed => 2,
            Self::SessionEnding => 3,
            Self::Requested => 4,
            Self::EventLoopFailed => 5,
        }
    }

    /// Decodes a `WPARAM` written by [`ShutdownReason::to_wparam`].
    fn from_wparam(value: usize) -> Option<Self> {
        match value {
            1 => Some(Self::CtrlC),
            2 => Some(Self::ConsoleClosed),
            3 => Some(Self::SessionEnding),
            4 => Some(Self::Requested),
            5 => Some(Self::EventLoopFailed),
            _ => None,
        }
    }
}

/// Something the WM thread has to react to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Fenestra must shut down. Delivered exactly once; the loop ends after the handler
    /// returns. When the reason is [`ShutdownReason::SessionEnding`], Windows may end the
    /// process right after that, so all cleanup has to happen inside the handler.
    Shutdown(ShutdownReason),
}

/// Why the event loop could not be created or failed while running.
#[derive(Debug)]
pub enum EventLoopError {
    /// An event loop already exists in this process.
    AlreadyExists,
    /// A Win32 call needed to set up the loop failed.
    Setup {
        /// What was being set up.
        step: &'static str,
        /// The underlying Win32 error.
        source: windows::core::Error,
    },
    /// Reading the next message from the queue failed.
    MessageLoop(windows::core::Error),
}

impl fmt::Display for EventLoopError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyExists => write!(f, "an event loop already exists in this process"),
            Self::Setup { step, source } => write!(f, "failed to {step}: {source}"),
            Self::MessageLoop(e) => write!(f, "failed to read the next window message: {e}"),
        }
    }
}

impl std::error::Error for EventLoopError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::AlreadyExists => None,
            Self::Setup { source, .. } => Some(source),
            Self::MessageLoop(e) => Some(e),
        }
    }
}

fn setup_error(step: &'static str) -> impl FnOnce(windows::core::Error) -> EventLoopError {
    move |source| EventLoopError::Setup { step, source }
}

/// The WM thread's event loop.
///
/// Owns a hidden top-level window (never shown) that receives sign-out and shutdown
/// messages, and a console control handler for Ctrl+C and closing the console. It belongs
/// to the thread that created it and can't be sent to another thread.
///
/// Dropping it removes the console handler, destroys the window and unregisters its class.
#[derive(Debug)]
pub struct EventLoop {
    instance: HINSTANCE,
    class_registered: bool,
    window: HWND,
    console_handler_installed: bool,
}

impl EventLoop {
    /// Creates the hidden window and installs the console control handler.
    ///
    /// # Errors
    ///
    /// - [`EventLoopError::AlreadyExists`] if this process already has an event loop.
    /// - [`EventLoopError::Setup`] if a Win32 call needed for the window, the console
    ///   handler or the shutdown event fails. Everything set up so far is undone.
    pub fn new() -> Result<Self, EventLoopError> {
        if LOOP_EXISTS
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(EventLoopError::AlreadyExists);
        }
        SHUTDOWN_REASON.with(|reason| reason.set(None));

        // From here on, `Drop` undoes whatever has been set up if a later step fails.
        let mut event_loop = Self {
            instance: HINSTANCE::default(),
            class_registered: false,
            window: HWND::default(),
            console_handler_installed: false,
        };

        // SAFETY: `None` asks for the handle of the current executable, which stays loaded
        // for the life of the process; no pointer is passed.
        let module =
            unsafe { GetModuleHandleW(None) }.map_err(setup_error("get the module handle"))?;
        event_loop.instance = HINSTANCE::from(module);

        let class = WNDCLASSEXW {
            cbSize: u32::try_from(size_of::<WNDCLASSEXW>()).unwrap_or(u32::MAX),
            lpfnWndProc: Some(window_proc),
            hInstance: event_loop.instance,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        // SAFETY: `class` is a fully initialized `WNDCLASSEXW` on the stack that outlives
        // the call, `cbSize` matches its size, and `CLASS_NAME` is a static wide string.
        if unsafe { RegisterClassExW(&raw const class) } == 0 {
            return Err(setup_error("register the event window class")(
                windows::core::Error::from_thread(),
            ));
        }
        event_loop.class_registered = true;

        // SAFETY: the class was registered above with this instance; both strings are
        // static wide strings. No parent makes it a top-level window, which Windows needs
        // to send it WM_QUERYENDSESSION/WM_ENDSESSION. Without WS_VISIBLE it is never shown.
        event_loop.window = unsafe {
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
                Some(event_loop.instance),
                None,
            )
        }
        .map_err(setup_error("create the event window"))?;

        let done = SHUTDOWN_DONE.load(Ordering::Acquire);
        if done.is_null() {
            // SAFETY: default security, no name, so no pointer is passed. Manual reset and
            // initially unset: it stays set once shutdown has finished.
            let event = unsafe { CreateEventW(None, true, false, None) }
                .map_err(setup_error("create the shutdown event"))?;
            SHUTDOWN_DONE.store(event.0, Ordering::Release);
        } else {
            // A previous loop in this process already shut down and left the event set.
            // SAFETY: the event was created by an earlier `new` and is never closed.
            unsafe { ResetEvent(HANDLE(done)) }.map_err(setup_error("reset the shutdown event"))?;
        }

        SHUTDOWN_TARGET.store(event_loop.window.0, Ordering::Release);
        // SAFETY: `console_ctrl_handler` matches `PHANDLER_ROUTINE`, is a plain function
        // that lives for the whole process, and is removed again in `Drop`.
        unsafe { SetConsoleCtrlHandler(Some(console_ctrl_handler), true) }
            .map_err(setup_error("install the console control handler"))?;
        event_loop.console_handler_installed = true;

        Ok(event_loop)
    }

    /// Runs the message loop until Fenestra shuts down, and returns why.
    ///
    /// `handler` receives every [`Event`] on this thread. It receives
    /// [`Event::Shutdown`] exactly once before `run` returns, also when the loop fails.
    /// A panic in `handler` is caught (the panic hook still sees it) and shuts the loop
    /// down, because unwinding out of a window procedure would abort the process.
    ///
    /// # Errors
    ///
    /// [`EventLoopError::MessageLoop`] if reading the message queue fails. The handler has
    /// already received [`Event::Shutdown`] with [`ShutdownReason::EventLoopFailed`].
    pub fn run<F: FnMut(Event)>(&self, mut handler: F) -> Result<ShutdownReason, EventLoopError> {
        let handler: &mut Handler<'_> = &mut handler;
        let handler = NonNull::from(handler);
        // SAFETY: only the lifetime is changed. The pointer is stored in `HANDLER` and
        // `_registration` clears it when this function returns or unwinds, so it is never
        // used after `handler` goes out of scope.
        let handler: NonNull<Handler<'static>> = unsafe { std::mem::transmute(handler) };
        HANDLER.with(|slot| slot.set(Some(handler)));
        let _registration = HandlerRegistration;

        let mut msg = MSG::default();
        loop {
            // SAFETY: `msg` is a valid, writable `MSG` on the stack. `None` reads messages
            // for every window of this thread and thread messages such as WM_QUIT.
            let result = unsafe { GetMessageW(&raw mut msg, None, 0, 0) };
            match result.0 {
                0 => break,
                -1 => {
                    let error = windows::core::Error::from_thread();
                    begin_shutdown(ShutdownReason::EventLoopFailed);
                    return Err(EventLoopError::MessageLoop(error));
                }
                _ => {
                    // SAFETY: `msg` was just filled in by `GetMessageW`.
                    let _ = unsafe { TranslateMessage(&raw const msg) };
                    // SAFETY: as above; this calls `window_proc` for our window.
                    unsafe { DispatchMessageW(&raw const msg) };
                }
            }
        }

        // WM_QUIT is only posted by `begin_shutdown`, unless someone else posted one to
        // this thread; treat that as a request to quit.
        begin_shutdown(ShutdownReason::Requested);
        Ok(SHUTDOWN_REASON
            .with(Cell::get)
            .unwrap_or(ShutdownReason::Requested))
    }
}

impl Drop for EventLoop {
    fn drop(&mut self) {
        if self.console_handler_installed {
            // SAFETY: removes the handler installed in `new`; no pointers involved.
            let _ = unsafe { SetConsoleCtrlHandler(Some(console_ctrl_handler), false) };
        }
        SHUTDOWN_TARGET.store(null_mut(), Ordering::Release);
        if !self.window.is_invalid() {
            // SAFETY: the window was created by this loop on this thread (`EventLoop` is
            // not `Send`) and is destroyed only here.
            let _ = unsafe { DestroyWindow(self.window) };
        }
        if self.class_registered {
            // SAFETY: the class was registered in `new` with this instance, and its only
            // window was destroyed above.
            let _ = unsafe { UnregisterClassW(CLASS_NAME, Some(self.instance)) };
        }
        LOOP_EXISTS.store(false, Ordering::Release);
    }
}

/// Clears `HANDLER` when [`EventLoop::run`] returns or unwinds.
struct HandlerRegistration;

impl Drop for HandlerRegistration {
    fn drop(&mut self) {
        HANDLER.with(|slot| slot.set(None));
    }
}

/// Calls the handler of the active `run`, unless it is already running further up the
/// stack. A panic in the handler is caught here so it can't unwind into Windows; the panic
/// hook has already logged it.
fn dispatch(event: Event) {
    HANDLER.with(|slot| {
        let Some(mut handler) = slot.take() else {
            return;
        };
        // SAFETY: the pointer was set by `run`, which is still on the stack (it clears the
        // slot before returning). It was taken out of the slot, so no other reference to
        // the handler exists while this one is used.
        let handler_ref = unsafe { handler.as_mut() };
        let _ = catch_unwind(AssertUnwindSafe(|| handler_ref(event)));
        slot.set(Some(handler));
    });
}

/// Runs the shutdown sequence once: hands [`Event::Shutdown`] to the handler, signals the
/// console handler that shutdown is done and ends the message loop.
fn begin_shutdown(reason: ShutdownReason) {
    if SHUTDOWN_REASON.with(Cell::get).is_some() {
        return;
    }
    SHUTDOWN_REASON.with(|slot| slot.set(Some(reason)));

    // Even if the handler panics, the loop still ends below.
    dispatch(Event::Shutdown(reason));

    let done = SHUTDOWN_DONE.load(Ordering::Acquire);
    if !done.is_null() {
        // SAFETY: the event was created in `EventLoop::new` and is never closed.
        let _ = unsafe { SetEvent(HANDLE(done)) };
    }
    // SAFETY: no preconditions; posts WM_QUIT to this thread's queue.
    unsafe { PostQuitMessage(0) };
}

/// Window procedure of the hidden event window. Must never unwind: `dispatch` catches
/// panics from the handler.
unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // Allow the session to end; we clean up on WM_ENDSESSION.
        WM_QUERYENDSESSION => LRESULT(1),
        // Sent by `taskkill` (without `/F`) and similar tools. The default would destroy
        // the window and leave Fenestra running without it, so shut down instead.
        WM_CLOSE => {
            begin_shutdown(ShutdownReason::Requested);
            LRESULT(0)
        }
        WM_ENDSESSION => {
            // Windows may end the process as soon as this returns, so the whole shutdown
            // sequence runs here.
            if wparam.0 != 0 {
                begin_shutdown(ShutdownReason::SessionEnding);
            }
            LRESULT(0)
        }
        WM_FENESTRA_SHUTDOWN => {
            let reason = ShutdownReason::from_wparam(wparam.0).unwrap_or(ShutdownReason::Requested);
            begin_shutdown(reason);
            LRESULT(0)
        }
        // SAFETY: forwards the unchanged arguments Windows passed to this procedure.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// Console control handler. Windows calls it on a separate thread, so it only posts a
/// message to the WM thread. When the process will be ended right after it returns, it
/// waits (bounded) until the WM thread has finished shutting down.
unsafe extern "system" fn console_ctrl_handler(ctrl_type: u32) -> BOOL {
    let Some(reason) = ShutdownReason::from_console_event(ctrl_type) else {
        return false.into();
    };
    let target = HWND(SHUTDOWN_TARGET.load(Ordering::Acquire));
    if target.is_invalid() {
        // No loop to tell; let the default handler end the process.
        return false.into();
    }
    // SAFETY: posting to a window of another thread is allowed; if the window was
    // destroyed in the meantime the call fails and the default handler takes over.
    let posted = unsafe {
        PostMessageW(
            Some(target),
            WM_FENESTRA_SHUTDOWN,
            WPARAM(reason.to_wparam()),
            LPARAM(0),
        )
    };
    if posted.is_err() {
        return false.into();
    }

    if reason.ends_process_after_handler() {
        let done = SHUTDOWN_DONE.load(Ordering::Acquire);
        if !done.is_null() {
            // SAFETY: the event is never closed, so the handle stays valid; the wait is
            // bounded by `CONSOLE_CLOSE_WAIT_MS`.
            // Whether shutdown finished or the wait timed out, there is nothing more to do.
            let _ = unsafe { WaitForSingleObject(HANDLE(done), CONSOLE_CLOSE_WAIT_MS) };
        }
    }
    true.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_c_and_ctrl_break_map_to_ctrl_c() {
        assert_eq!(
            ShutdownReason::from_console_event(CTRL_C_EVENT),
            Some(ShutdownReason::CtrlC)
        );
        assert_eq!(
            ShutdownReason::from_console_event(CTRL_BREAK_EVENT),
            Some(ShutdownReason::CtrlC)
        );
    }

    #[test]
    fn closing_the_console_maps_to_console_closed() {
        assert_eq!(
            ShutdownReason::from_console_event(CTRL_CLOSE_EVENT),
            Some(ShutdownReason::ConsoleClosed)
        );
    }

    #[test]
    fn logoff_and_shutdown_map_to_session_ending() {
        assert_eq!(
            ShutdownReason::from_console_event(CTRL_LOGOFF_EVENT),
            Some(ShutdownReason::SessionEnding)
        );
        assert_eq!(
            ShutdownReason::from_console_event(CTRL_SHUTDOWN_EVENT),
            Some(ShutdownReason::SessionEnding)
        );
    }

    #[test]
    fn unknown_console_event_is_ignored() {
        assert_eq!(ShutdownReason::from_console_event(42), None);
    }

    #[test]
    fn only_close_and_session_end_wait_for_shutdown() {
        assert!(ShutdownReason::ConsoleClosed.ends_process_after_handler());
        assert!(ShutdownReason::SessionEnding.ends_process_after_handler());
        assert!(!ShutdownReason::CtrlC.ends_process_after_handler());
    }

    #[test]
    fn every_reason_survives_the_wparam_round_trip() {
        for reason in [
            ShutdownReason::CtrlC,
            ShutdownReason::ConsoleClosed,
            ShutdownReason::SessionEnding,
            ShutdownReason::Requested,
            ShutdownReason::EventLoopFailed,
        ] {
            assert_eq!(
                ShutdownReason::from_wparam(reason.to_wparam()),
                Some(reason)
            );
        }
    }

    #[test]
    fn unknown_wparam_is_rejected() {
        assert_eq!(ShutdownReason::from_wparam(0), None);
        assert_eq!(ShutdownReason::from_wparam(99), None);
    }
}
