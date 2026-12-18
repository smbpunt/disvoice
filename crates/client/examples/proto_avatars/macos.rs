//! AppKit reads and the activation policy of the prototype, by
//! `objc_msgSend` (AppKit is linked by GPUI). Nothing here touches
//! another application: the prototype never becomes active, and only
//! its own window is looked at.

use std::ffi::{CString, c_void};

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const i8) -> *mut c_void;
    fn sel_registerName(name: *const i8) -> *mut c_void;
    fn objc_msgSend();
}

fn sel(name: &str) -> *mut c_void {
    let c = CString::new(name).unwrap_or_default();
    // SAFETY: registering a selector name is always valid.
    unsafe { sel_registerName(c.as_ptr()) }
}

/// `[NSApplication sharedApplication]`.
fn app() -> *mut c_void {
    let c = CString::new("NSApplication").unwrap_or_default();
    // SAFETY: `sharedApplication` takes no argument and returns the
    // application object.
    unsafe {
        let send: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        send(objc_getClass(c.as_ptr()), sel("sharedApplication"))
    }
}

/// `NSApplicationActivationPolicyAccessory` (1): no Dock icon, not
/// activated at launch.
pub fn accessory() -> bool {
    // SAFETY: `setActivationPolicy:` takes an NSInteger, returns BOOL.
    unsafe {
        let send: extern "C" fn(*mut c_void, *mut c_void, isize) -> i8 =
            std::mem::transmute(objc_msgSend as *const ());
        send(app(), sel("setActivationPolicy:"), 1) != 0
    }
}

/// Is the prototype the active application?
pub fn is_active() -> bool {
    // SAFETY: `isActive` returns BOOL.
    unsafe {
        let send: extern "C" fn(*mut c_void, *mut c_void) -> i8 =
            std::mem::transmute(objc_msgSend as *const ());
        send(app(), sel("isActive")) != 0
    }
}

/// `[NSApp deactivate]`: hands activation back to the previous app.
pub fn deactivate() {
    // SAFETY: `deactivate` takes no argument and returns nothing.
    unsafe {
        let send: extern "C" fn(*mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const ());
        send(app(), sel("deactivate"));
    }
}

/// The first visible window of the prototype (it has only one).
fn our_window() -> Option<*mut c_void> {
    // SAFETY: `windows` returns an NSArray, `count` an NSUInteger,
    // `objectAtIndex:` an object, `isVisible` a BOOL.
    unsafe {
        let obj: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let count: extern "C" fn(*mut c_void, *mut c_void) -> usize =
            std::mem::transmute(objc_msgSend as *const ());
        let at: extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let flag: extern "C" fn(*mut c_void, *mut c_void) -> i8 =
            std::mem::transmute(objc_msgSend as *const ());
        let windows = obj(app(), sel("windows"));
        if windows.is_null() {
            return None;
        }
        (0..count(windows, sel("count")))
            .map(|i| at(windows, sel("objectAtIndex:"), i))
            .find(|w| !w.is_null() && flag(*w, sel("isVisible")) != 0)
    }
}

/// Window server number of our window, for `screencapture -l`.
pub fn window_number() -> Option<isize> {
    let window = our_window()?;
    // SAFETY: `windowNumber` returns an NSInteger.
    unsafe {
        let send: extern "C" fn(*mut c_void, *mut c_void) -> isize =
            std::mem::transmute(objc_msgSend as *const ());
        Some(send(window, sel("windowNumber")))
    }
}

/// Is any part of our window visible on screen
/// (`NSWindowOcclusionStateVisible`), and is it the key window?
pub fn visibility() -> (bool, bool) {
    let Some(window) = our_window() else {
        return (false, false);
    };
    // SAFETY: `occlusionState` returns an NSUInteger, `isKeyWindow` a
    // BOOL.
    unsafe {
        let state: extern "C" fn(*mut c_void, *mut c_void) -> usize =
            std::mem::transmute(objc_msgSend as *const ());
        let key: extern "C" fn(*mut c_void, *mut c_void) -> i8 =
            std::mem::transmute(objc_msgSend as *const ());
        (
            state(window, sel("occlusionState")) & (1 << 1) != 0,
            key(window, sel("isKeyWindow")) != 0,
        )
    }
}

/// Name of the frontmost application, read with `lsappinfo`.
pub fn front_app() -> String {
    let run = |args: &[&str]| {
        std::process::Command::new("lsappinfo")
            .args(args)
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .unwrap_or_default()
    };
    let front = run(&["front"]);
    let info = run(&["info", "-only", "name", &front]);
    info.split('"').nth(1).unwrap_or_default().to_owned()
}
