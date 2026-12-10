//! Push-to-talk key and global shortcuts (F101, F103, F145):
//! the [`InputListener`] of each system, listen-only (nothing is
//! ever swallowed), and the "unavailable" listener of other systems (F129).

#[cfg(any(target_os = "macos", windows, test))]
mod keymap;
#[cfg(any(target_os = "macos", windows, test))]
mod layer;
#[cfg(target_os = "macos")]
mod macos;
mod unavailable;
#[cfg(windows)]
mod windows;

use disvoice_client_core::InputListener;

/// Global listening for the key and shortcuts on this system; on a
/// system with no implementation (or if it fails to start), a listener
/// that always answers [`disvoice_client_core::InputError::Unavailable`]:
/// push-to-talk is reported unavailable and the rest of the client works.
pub fn listener() -> Box<dyn InputListener> {
    #[cfg(target_os = "macos")]
    match macos::MacInput::start() {
        Ok(listener) => return Box::new(listener),
        Err(error) => tracing::warn!("key listening unavailable: {error}"),
    }
    #[cfg(windows)]
    match windows::WindowsInput::start() {
        Ok(listener) => return Box::new(listener),
        Err(error) => tracing::warn!("key listening unavailable: {error}"),
    }
    Box::new(unavailable::Unavailable)
}

/// URL of the system settings where key reading can be authorised
/// (F103); `None` where no authorisation is requested.
pub fn permission_settings_url() -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        Some("x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent")
    } else {
        None
    }
}
