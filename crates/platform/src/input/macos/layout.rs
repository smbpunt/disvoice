//! Active keyboard layout on macOS: the character of each key
//! code, without modifier and with Shift alone (`UCKeyTranslate`).
//! Read on each listen, it gives the code of a character key from the
//! first press, whatever the held modifiers.
//!
//! The input source functions (`TIS…`) are only allowed on the
//! main thread of an application with an interface: called from another thread
//! at the same time as it (GPUI uses them on every key), the system
//! kills the application. Reading is therefore delegated to the main thread.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

use dispatch2::DispatchQueue;
use objc2_core_foundation::{CFData, CFRetained, CFType};

use super::super::layer::KeyChars;

/// Key codes scanned (the macOS virtual keyboard has 128).
const CODES: u16 = 128;
/// `kUCKeyActionDown`.
const KEY_DOWN: u16 = 0;
/// `kUCKeyTranslateNoDeadKeysMask`: a dead key returns its character.
const NO_DEAD_KEYS: u32 = 1;
/// Modifier state for `UCKeyTranslate` (`shiftKey >> 8`).
const SHIFT_STATE: u32 = 0x02;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
    fn TISGetInputSourceProperty(source: *mut c_void, key: *const c_void) -> *const c_void;
    fn LMGetKbdType() -> u8;
    #[allow(clippy::too_many_arguments)]
    fn UCKeyTranslate(
        layout: *const c_void,
        code: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead_key_state: *mut u32,
        max_length: usize,
        length: *mut usize,
        text: *mut u16,
    ) -> i32;
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
}

/// Maximum wait for the main thread's read.
const MAIN_THREAD_WAIT: Duration = Duration::from_secs(2);

/// Characters of each key code on the active layout, read by
/// the main thread; empty if it does not answer in time (no event
/// loop runs there, in tests for example) or if the layout cannot
/// be read.
pub(super) fn current() -> Vec<KeyChars> {
    let (answer, reply) = mpsc::channel();
    DispatchQueue::main().exec_async(move || {
        // Nobody is waiting after the timeout: the answer is lost.
        let _ = answer.send(read());
    });
    reply.recv_timeout(MAIN_THREAD_WAIT).unwrap_or_default()
}

/// Reading the layout, on the main thread only; empty if
/// it cannot be read (input source without a Unicode layout).
fn read() -> Vec<KeyChars> {
    // SAFETY: function without arguments; the result, owned (the
    // "Copy" rule), is taken over by `CFRetained`, which frees it.
    let source = NonNull::new(unsafe { TISCopyCurrentKeyboardLayoutInputSource() });
    let Some(source) = source else {
        return Vec::new();
    };
    // SAFETY: non-null pointer returned owned by the system.
    let source: CFRetained<CFType> = unsafe { CFRetained::from_raw(source.cast()) };
    let raw: *const CFType = &*source;
    // SAFETY: source valid as long as `source` lives; the key is a
    // system constant. The result is not owned (the "Get" rule)
    // and lives as long as the source.
    let data = unsafe {
        TISGetInputSourceProperty(raw.cast_mut().cast(), kTISPropertyUnicodeKeyLayoutData)
    };
    // SAFETY: the "Unicode layout" property is a `CFData`, valid
    // as long as the source lives (until the end of this function).
    let Some(data) = (unsafe { data.cast::<CFData>().as_ref() }) else {
        return Vec::new();
    };
    // SAFETY: function without arguments.
    let keyboard = u32::from(unsafe { LMGetKbdType() });
    let layout = data.byte_ptr().cast::<c_void>();
    (0..CODES)
        .map(|code| KeyChars {
            code,
            base: translate(layout, keyboard, code, 0),
            shifted: translate(layout, keyboard, code, SHIFT_STATE),
        })
        .collect()
}

/// Character produced by a key code with these modifiers; `None`
/// if there is none, or several.
fn translate(layout: *const c_void, keyboard: u32, code: u16, modifiers: u32) -> Option<char> {
    let mut units = [0u16; 4];
    let mut length = 0usize;
    let mut dead = 0u32;
    // SAFETY: `layout` points to the Unicode layout, valid during
    // the call; buffer of 4 UTF-16 units and valid lengths; the
    // system writes at most `units.len()` units.
    let status = unsafe {
        UCKeyTranslate(
            layout,
            code,
            KEY_DOWN,
            modifiers,
            keyboard,
            NO_DEAD_KEYS,
            &mut dead,
            units.len(),
            &mut length,
            units.as_mut_ptr(),
        )
    };
    if status != 0 {
        return None;
    }
    let mut chars = char::decode_utf16(units[..length.min(units.len())].iter().copied());
    let single = chars.next()?.ok()?;
    (chars.next().is_none() && !single.is_control()).then_some(single)
}
