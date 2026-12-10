//! Push-to-talk key and global shortcuts on macOS (F101, F103,
//! F145): a single `CGEventTap` for all lines, listen-only
//! (`ListenOnly`), at session level. The system only sends
//! a copy: the foreground application, a game for example,
//! still receives the key.
//!
//! A dedicated thread runs the event loop (`CFRunLoop`) that
//! calls the callback; [`MacInput::watch`] creates the tap on the
//! calling thread and adds it to that loop. The keyboard asks for the
//! "Input Monitoring" permission (F103).
//!
//! A release can be missed (secure input, locked screen,
//! permission withdrawn during the press). On each loop turn
//! (250 ms), for each held line, the real state is read again
//! (`CGEventSource…State`, and the permission): no longer pressed, it is
//! released. The microphone never stays open, and a shortcut whose
//! release was missed counts again on the next press.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use disvoice_client_core::{InputError, InputListener, InputSink, Refusals, WatchList};
use objc2_core_foundation::{
    CFMachPort, CFRetained, CFRunLoop, CFRunLoopRunResult, CFRunLoopSource, kCFRunLoopCommonModes,
    kCFRunLoopDefaultMode,
};
use objc2_core_graphics::{
    CGEvent, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy,
    CGEventType, CGPreflightListenEventAccess, CGRequestListenEventAccess,
};

mod context;
mod event;
mod layout;
mod target;

use super::keymap;
use context::{TapContext, TapEntry};
use event::seen;
use target::MacTarget;

/// Duration of one tap loop turn, in seconds: the maximum delay to
/// notice the stop or to free a removed tap.
const LOOP_TURN: f64 = 0.25;

/// Tap callback, called by CoreGraphics on the loop thread.
///
/// # Safety
///
/// `user_info` is the `TapContext` given when the tap was created, and
/// `event` an event valid for the duration of the call.
unsafe extern "C-unwind" fn on_event(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: `user_info` points to the tap's `TapContext`, freed
    // by the loop thread only after the source is removed and
    // the current turn is over, hence never during a callback.
    let context = unsafe { &*user_info.cast::<TapContext>() };
    // SAFETY: event valid during the call (CoreGraphics contract).
    let event_ref = unsafe { event.as_ref() };
    if let Some(seen) = seen(kind, event_ref) {
        context.handle(seen);
    }
    // Listen-only: the returned value is ignored, the event carries on
    // its way to the foreground application.
    event.as_ptr()
}

/// Running tap.
struct Tap {
    context: Arc<TapContext>,
    port: CFRetained<CFMachPort>,
    source: CFRetained<CFRunLoopSource>,
}

/// Removed tap, freed by the loop thread between two turns.
struct Retired(#[allow(dead_code)] Tap);

// SAFETY: a removed tap is only freed, by the loop
// thread; freeing CoreFoundation objects from a thread other than the one
// that created them is allowed.
unsafe impl Send for Retired {}

/// Tap loop, passed from the thread that runs it.
struct LoopHandle(CFRetained<CFRunLoop>);

// SAFETY: the `CFRunLoop` functions used from another thread
// (adding and removing a source, waking up) are thread-safe, according to
// Apple's documentation.
unsafe impl Send for LoopHandle {}

/// Running tap, seen from the loop thread for the safety net.
type Current = Arc<Mutex<Option<Arc<TapContext>>>>;

/// Global key listening on macOS.
pub(crate) struct MacInput {
    run_loop: CFRetained<CFRunLoop>,
    tap: Option<Tap>,
    current: Current,
    retired: mpsc::Sender<Retired>,
    stop: Arc<AtomicBool>,
}

// SAFETY: `MacInput` is used by one thread at a time (`&mut self`),
// and its CoreFoundation objects serve only for thread-safe calls
// (source added to or removed from the loop, wake-up, tap enabled or
// disabled, port invalidated). The context is touched only under its lock
// or through atomics.
unsafe impl Send for MacInput {}

impl MacInput {
    /// Starts the loop thread, without listening to anything yet.
    pub(crate) fn start() -> std::io::Result<Self> {
        let (handle_tx, handle_rx) = mpsc::channel();
        let (retired, graveyard) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let current = Current::default();
        let checked = Arc::clone(&current);
        thread::Builder::new()
            .name("disvoice-touche".to_owned())
            .spawn(move || run_loop(&handle_tx, &graveyard, &checked, &stopping))?;
        let LoopHandle(run_loop) = handle_rx
            .recv()
            .map_err(|_| std::io::Error::other("event loop not found"))?;
        Ok(Self {
            run_loop,
            tap: None,
            current,
            retired,
            stop,
        })
    }

    fn current(&self) -> std::sync::MutexGuard<'_, Option<Arc<TapContext>>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn common_modes() -> Option<&'static objc2_core_foundation::CFRunLoopMode> {
        // SAFETY: reading a CoreFoundation constant.
        unsafe { kCFRunLoopCommonModes }
    }

    /// Creates the tap for the context's lines and adds it to the loop.
    fn create_tap(&self, context: &Arc<TapContext>) -> Result<Tap, InputError> {
        let user_info: *const TapContext = Arc::as_ptr(context);
        // SAFETY: `on_event` honours the callback contract; the context
        // stays at the same address (`Arc`) and lives at least until the
        // tap is freed by the loop thread, after the source is
        // removed. Without a source in a loop, no callback happens.
        let port = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::ListenOnly,
                context.mask(),
                Some(on_event),
                user_info.cast_mut().cast(),
            )
        }
        .ok_or(InputError::PermissionDenied)?;
        context
            .port
            .store(NonNull::from(&*port).as_ptr(), Ordering::Release);
        let Some(source) = CFMachPort::new_run_loop_source(None, Some(&port), 0) else {
            port.invalidate();
            return Err(InputError::Unavailable);
        };
        self.run_loop
            .add_source(Some(&source), Self::common_modes());
        CGEvent::tap_enable(&port, true);
        self.run_loop.wake_up();
        Ok(Tap {
            context: Arc::clone(context),
            port,
            source,
        })
    }
}

/// Loop thread: serves the taps, frees the removed ones
/// between two turns, never during a callback, and reads the real state of
/// the held key again on each turn (safety net).
fn run_loop(
    handle: &mpsc::Sender<LoopHandle>,
    graveyard: &mpsc::Receiver<Retired>,
    watching: &Mutex<Option<Arc<TapContext>>>,
    stop: &AtomicBool,
) {
    let Some(current) = CFRunLoop::current() else {
        return;
    };
    if handle.send(LoopHandle(current)).is_err() {
        return;
    }
    while !stop.load(Ordering::Acquire) {
        // SAFETY: reading a CoreFoundation constant.
        let mode = unsafe { kCFRunLoopDefaultMode };
        let result = CFRunLoop::run_in_mode(mode, LOOP_TURN, false);
        while let Ok(retired) = graveyard.try_recv() {
            drop(retired);
        }
        let watched = watching
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(context) = watched {
            context.check();
        }
        // Without a tap, the loop returns immediately: wait for one turn.
        if result == CFRunLoopRunResult::Finished {
            thread::sleep(Duration::from_secs_f64(LOOP_TURN));
        }
    }
}

/// Lines the tap can follow, and those refused: key unknown
/// to a Mac, or keyboard without the "Input Monitoring" permission
/// (F103). In the latter case, the system prompt opens, once
/// per tap; the user captures the key or shortcut again
/// after granting it. Mouse buttons are still followed.
fn entries(list: &WatchList) -> (Vec<TapEntry>, Refusals) {
    let mut entries = Vec::new();
    let mut refusals = Refusals::new();
    let mut denied = false;
    // The layout is read only if a character key is followed.
    let layout = if keymap::entries(list)
        .any(|(_, binding, _)| matches!(keymap::target(binding), Some(keymap::Target::Char(_))))
    {
        layout::current()
    } else {
        Vec::new()
    };
    for (line, binding, modifiers) in keymap::entries(list) {
        match MacTarget::of(binding, &layout) {
            Err(error) => refusals.push((line, error)),
            Ok(target) if target.needs_permission() && !CGPreflightListenEventAccess() => {
                denied = true;
                refusals.push((line, InputError::PermissionDenied));
            }
            Ok(target) => entries.push(TapEntry::new(line, target, modifiers)),
        }
    }
    if denied {
        CGRequestListenEventAccess();
    }
    (entries, refusals)
}

impl InputListener for MacInput {
    fn watch(&mut self, list: &WatchList, sink: InputSink) -> Refusals {
        self.unwatch();
        let (entries, mut refusals) = entries(list);
        if entries.is_empty() {
            return refusals;
        }
        let lines: Vec<_> = entries.iter().map(|entry| entry.line).collect();
        let context = Arc::new(TapContext::new(entries, sink));
        match self.create_tap(&context) {
            Ok(tap) => {
                *self.current() = Some(context);
                self.tap = Some(tap);
            }
            Err(error) => {
                // Nothing was written: the tap never ran.
                refusals.extend(lines.into_iter().map(|line| (line, error.clone())));
            }
        }
        refusals
    }

    fn unwatch(&mut self) {
        let Some(tap) = self.tap.take() else {
            return;
        };
        CGEvent::tap_enable(&tap.port, false);
        *self.current() = None;
        tap.context.release();
        self.run_loop
            .remove_source(Some(&tap.source), Self::common_modes());
        tap.port.invalidate();
        self.run_loop.wake_up();
        // Loop thread stopped: no more callbacks, the tap can be
        // freed here.
        if let Err(mpsc::SendError(retired)) = self.retired.send(Retired(tap)) {
            drop(retired);
        }
    }
}

impl Drop for MacInput {
    fn drop(&mut self) {
        self.unwatch();
        self.stop.store(true, Ordering::Release);
        self.run_loop.wake_up();
    }
}

#[cfg(test)]
mod tests;
