//! Push-to-talk key and global shortcuts on Windows (F101, F145):
//! Raw Input with `RIDEV_INPUTSINK`.
//! A hidden window, never shown, receives a copy of keyboard and mouse
//! input even when another application has focus;
//! nothing is swallowed, the foreground game receives the key. The window has
//! its own thread and its own message pump.
//!
//! Raw Input does not guarantee the release: a game launched as
//! administrator in the foreground or the secure desktop (Ctrl+Alt+Del)
//! hold it back. A timer (4 times per second, no effect if nothing
//! is held) therefore reads the real state of the held keys again
//! (`GetAsyncKeyState`) and signals "released" if none is
//! pressed anymore: the microphone never stays open. A shortcut's
//! modifiers are read the same way, when its key is pressed.
//!
//! The device (keyboard, mouse, or both) is registered with Raw
//! Input only while listening, and removed (`RIDEV_REMOVE`) afterwards: outside
//! voice, nothing is read. Registration applies to the whole
//! process: a single listener at a time (the client only creates one, through
//! `listener()`). It is done on the window's thread, by message.

use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;

use disvoice_client_core::{InputError, InputListener, InputSink, Refusals, WatchList};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICE_FLAGS, RAWINPUTHEADER,
    RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
    RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW,
    GetWindowLongPtrW, MSG, PostMessageW, PostQuitMessage, RI_KEY_BREAK, RI_KEY_E0, RegisterClassW,
    SetTimer, SetWindowLongPtrW, TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_DESTROY,
    WM_INPUT, WM_NCDESTROY, WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::w;

mod target;
mod watched;

use target::{Seen, side_vk};
use watched::{Watched, entries};

/// Dummy Raw Input virtual code (part of an escaped sequence).
const VK_FAKE: u16 = 0xFF;

/// Period of the real key state re-read, in milliseconds.
const CHECK_PERIOD_MS: u32 = 250;

/// Raw Input usage page "generic desktop" (keyboard, mouse).
const GENERIC_DESKTOP: u16 = 0x01;

/// Identifier of the re-read timer.
const CHECK_TIMER: usize = 1;

/// Message to the window's thread: register the device (`wparam`:
/// Raw Input usage).
const WM_LISTEN: u32 = WM_APP + 1;

/// Message to the window's thread: remove the device (`wparam`:
/// Raw Input usage).
const WM_STOP: u32 = WM_APP + 2;

/// State shared between the listener and the hidden window.
type Shared = Mutex<Option<Watched>>;

/// Global key and shortcut listening on Windows.
pub(crate) struct WindowsInput {
    shared: Arc<Shared>,
    /// Hidden window, to stop it (`HWND` is not `Send`).
    window: isize,
}

impl WindowsInput {
    /// Creates the hidden window and registers the Raw Input listener, in a dedicated
    /// thread that runs its message pump.
    pub(crate) fn start() -> std::io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let for_window = Arc::clone(&shared);
        let (ready_tx, ready_rx) = mpsc::channel();
        thread::Builder::new()
            .name("disvoice-touche".to_owned())
            .spawn(move || pump(for_window, &ready_tx))?;
        let window = ready_rx
            .recv()
            .map_err(|_| std::io::Error::other("listener thread stopped"))?
            .map_err(std::io::Error::other)?;
        Ok(Self { shared, window })
    }

    fn watched(&self) -> std::sync::MutexGuard<'_, Option<Watched>> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Message to the window's thread (registration, removal, closing).
    fn post(&self, message: u32, wparam: usize) -> bool {
        // SAFETY: window of this process; posting a message is allowed
        // from any thread.
        unsafe {
            PostMessageW(
                Some(HWND(self.window as *mut _)),
                message,
                WPARAM(wparam),
                LPARAM(0),
            )
        }
        .is_ok()
    }
}

impl InputListener for WindowsInput {
    fn watch(&mut self, list: &WatchList, sink: InputSink) -> Refusals {
        self.unwatch();
        let (entries, mut refusals) = entries(list);
        if entries.is_empty() {
            return refusals;
        }
        let watched = Watched { entries, sink };
        let usages = watched.usages();
        let lines: Vec<_> = watched.entries.iter().map(|entry| entry.line).collect();
        *self.watched() = Some(watched);
        if !usages
            .iter()
            .all(|usage| self.post(WM_LISTEN, usize::from(*usage)))
        {
            self.unwatch();
            refusals.extend(
                lines
                    .into_iter()
                    .map(|line| (line, InputError::Unavailable)),
            );
        }
        refusals
    }

    fn unwatch(&mut self) {
        let Some(watched) = self.watched().take() else {
            return;
        };
        watched.sink.release_all();
        for usage in watched.usages() {
            self.post(WM_STOP, usize::from(usage));
        }
    }
}

impl Drop for WindowsInput {
    fn drop(&mut self) {
        self.unwatch();
        // Closing it stops the pump.
        self.post(WM_CLOSE, 0);
    }
}

/// Hidden window's thread: creation, then message pump until
/// closing.
fn pump(shared: Arc<Shared>, ready: &mpsc::Sender<Result<isize, String>>) {
    let window = match create_window(shared) {
        Ok(window) => window,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(window.0 as isize)).is_err() {
        // SAFETY: window created by this thread.
        let _ = unsafe { DestroyWindow(window) };
        return;
    }
    let mut message = MSG::default();
    // SAFETY: message pump of the thread that owns the window.
    unsafe {
        // -1 signals an error: the pump stops too.
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn create_window(shared: Arc<Shared>) -> Result<HWND, String> {
    let class = w!("DisvoiceInput");
    // SAFETY: class and window created on this thread, which carries the pump;
    // `window_proc` only reads the state stored in the window. If the class
    // already exists, `RegisterClassW` fails harmlessly and the window
    // is created with it.
    let window = unsafe {
        let instance = GetModuleHandleW(None).map_err(|error| error.to_string())?;
        let description = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&description);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!("Disvoice"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|error| error.to_string())?
    };
    let state = Box::into_raw(Box::new(shared));
    // SAFETY: the box is stored in the window and returned by
    // `WM_NCDESTROY`, the window's last message.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, state as isize) };
    if let Err(error) = start_timer(window) {
        // SAFETY: window created by this thread; its destruction returns the box.
        let _ = unsafe { DestroyWindow(window) };
        return Err(error);
    }
    Ok(window)
}

/// Starts the periodic re-read of the real key state.
fn start_timer(window: HWND) -> Result<(), String> {
    // SAFETY: timer of our window, stopped with it; `WM_TIMER`
    // arrives on this thread.
    match unsafe { SetTimer(Some(window), CHECK_TIMER, CHECK_PERIOD_MS, None) } {
        0 => Err("listener timer refused".to_owned()),
        _ => Ok(()),
    }
}

/// Registers (`listen`) or removes the keyboard or mouse from Raw Input, on
/// the window's thread.
fn register(window: HWND, usage: u16, listen: bool) {
    let (flags, target) = if listen {
        (RIDEV_INPUTSINK, window)
    } else {
        // Removal: without a target window, according to the documentation.
        (RIDEV_REMOVE, HWND::default())
    };
    let device = RAWINPUTDEVICE {
        usUsagePage: GENERIC_DESKTOP,
        usUsage: usage,
        dwFlags: RAWINPUTDEVICE_FLAGS(flags.0),
        hwndTarget: target,
    };
    // SAFETY: complete descriptor; registration applies to the process
    // (a single listener at a time).
    let result =
        unsafe { RegisterRawInputDevices(&[device], std::mem::size_of::<RAWINPUTDEVICE>() as u32) };
    if let Err(error) = result {
        tracing::warn!("Raw Input (usage {usage}, listen {listen}): {error}");
    }
}

/// Applies `action` to the followed key, if there is one.
fn with_watched(window: HWND, action: impl FnOnce(&Watched)) {
    // SAFETY: value stored by `create_window`, valid until
    // `WM_NCDESTROY`; read on the window's thread.
    let state = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const Arc<Shared>;
    // SAFETY: null before storing, otherwise the live box.
    if let Some(shared) = unsafe { state.as_ref() } {
        let watched = shared.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(watched) = watched.as_ref() {
            action(watched);
        }
    }
}

/// Hidden window's procedure.
extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_INPUT => {
            if let Some(seen) = read_input(lparam) {
                with_watched(window, |watched| watched.on_input(seen));
            }
        }
        WM_TIMER if wparam.0 == CHECK_TIMER => with_watched(window, Watched::check),
        WM_LISTEN | WM_STOP => {
            if let Ok(usage) = u16::try_from(wparam.0) {
                register(window, usage, message == WM_LISTEN);
            }
        }
        WM_DESTROY => {
            // SAFETY: end of this thread's pump.
            unsafe { PostQuitMessage(0) };
        }
        WM_NCDESTROY => {
            // SAFETY: window's last message: the box stored by
            // `create_window` is taken back only once, then cleared.
            unsafe {
                let state = SetWindowLongPtrW(window, GWLP_USERDATA, 0) as *mut Arc<Shared>;
                if !state.is_null() {
                    drop(Box::from_raw(state));
                }
            }
        }
        _ => {}
    }
    // SAFETY: default handling (also frees the Raw Input data).
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Reads a Raw Input event: keyboard key, or mouse buttons.
fn read_input(lparam: LPARAM) -> Option<Seen> {
    let mut raw = RAWINPUT::default();
    let mut size = std::mem::size_of::<RAWINPUT>() as u32;
    // SAFETY: buffer of `size` bytes; a keyboard or mouse input
    // fits in a `RAWINPUT` (only HID data is longer,
    // and it is not requested).
    let read = unsafe {
        GetRawInputData(
            HRAWINPUT(lparam.0 as *mut _),
            RID_INPUT,
            Some((&mut raw as *mut RAWINPUT).cast()),
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX || read == 0 {
        return None;
    }
    // SAFETY: union read according to `dwType`, filled by the system.
    unsafe {
        if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
            let keyboard = raw.data.keyboard;
            let flags = u32::from(keyboard.Flags);
            (keyboard.VKey != VK_FAKE).then_some(Seen::Key {
                vk: side_vk(keyboard.VKey, keyboard.MakeCode, flags & RI_KEY_E0 != 0),
                down: flags & RI_KEY_BREAK == 0,
            })
        } else if raw.header.dwType == RIM_TYPEMOUSE.0 {
            let flags = raw.data.mouse.Anonymous.Anonymous.usButtonFlags;
            (flags != 0).then_some(Seen::Mouse { flags })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests;
