//! The system's request for fewer animations (F497), read on demand,
//! without an observer or a permission request.
//!
//! - macOS: "Reduce motion", in the accessibility settings
//!   (`accessibilityDisplayShouldReduceMotion` of `NSWorkspace`).
//! - Windows: the animations inside the windows
//!   (`SPI_GETCLIENTAREAANIMATION`), "Animation effects" in the settings of
//!   Windows 11.
//! - Other systems: animations as usual.
//!
//! A reading that fails counts as animations as usual.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(target_os = "macos", windows)))]
mod unavailable;
#[cfg(windows)]
mod windows;

use std::sync::Arc;

use disvoice_client_core::desktop::MotionSetting;

/// The reading of this system.
pub fn system() -> Arc<dyn MotionSetting> {
    #[cfg(target_os = "macos")]
    {
        Arc::new(macos::ReduceMotion)
    }
    #[cfg(windows)]
    {
        Arc::new(windows::ClientAreaAnimation)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Arc::new(unavailable::Unavailable)
    }
}
