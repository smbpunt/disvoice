//! Keeps the prototype from ever becoming the active application, and
//! reports whether it did. The first run showed that GPUI's non-activating
//! panel still became key about one second after launch (the app is
//! activated by the system at launch); with the activation policy set to
//! "prohibited" before the window opens, the app cannot be activated.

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

fn app() -> *mut c_void {
    let c = CString::new("NSApplication").unwrap_or_default();
    // SAFETY: AppKit is linked by GPUI; `sharedApplication` takes no
    // argument and returns the application object.
    unsafe {
        let send: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        send(objc_getClass(c.as_ptr()), sel("sharedApplication"))
    }
}

/// `NSApplicationActivationPolicyAccessory` (1): no Dock icon, not
/// activated at launch. (Prohibited, 2, hides the window: nothing drawn.)
pub fn prohibit_activation() -> bool {
    // SAFETY: `setActivationPolicy:` takes an NSInteger and returns BOOL.
    unsafe {
        let send: extern "C" fn(*mut c_void, *mut c_void, isize) -> i8 =
            std::mem::transmute(objc_msgSend as *const ());
        send(app(), sel("setActivationPolicy:"), 1) != 0
    }
}

/// Whether the application is active, and whether it has a key window.
pub fn status() -> (bool, bool) {
    // SAFETY: `isActive` returns BOOL, `keyWindow` an object or nil.
    unsafe {
        let active: extern "C" fn(*mut c_void, *mut c_void) -> i8 =
            std::mem::transmute(objc_msgSend as *const ());
        let key: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let a = app();
        (
            active(a, sel("isActive")) != 0,
            !key(a, sel("keyWindow")).is_null(),
        )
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

/// Name of the frontmost application, read with `lsappinfo` (read only).
pub fn front_app() -> String {
    let front = std::process::Command::new("lsappinfo")
        .arg("front")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    std::process::Command::new("lsappinfo")
        .args(["info", "-only", "name", &front])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .unwrap_or_default()
}
