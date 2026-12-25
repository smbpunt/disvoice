//! The screen kept on while a watched share is in sight (F489): the
//! [`ScreenAwake`] of each system. The settings of the system are never
//! touched, no permission is needed, and the system takes the request back by
//! itself if the process ends without giving it back.
//!
//! - macOS: a power assertion (`IOPMAssertionCreateWithName`), listed by
//!   `pmset -g assertions`.
//! - Windows: a power request (`PowerCreateRequest`), listed by
//!   `powercfg /requests`. `SetThreadExecutionState` belongs to the thread
//!   that calls it, and the engine has none of its own.
//! - Other systems: nothing, the screen sleeps as usual.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(target_os = "macos", windows)))]
mod unavailable;
#[cfg(windows)]
mod windows;

use std::sync::Arc;
#[cfg(any(target_os = "macos", windows))]
use std::sync::{Mutex, MutexGuard, PoisonError};

use disvoice_client_core::desktop::ScreenAwake;

/// Why the screen stays on, for the tools of the system that list it.
#[cfg(any(target_os = "macos", windows))]
const REASON: &str = "Disvoice: watching a screen share";

/// The screen of this system, nothing asked yet.
pub fn system() -> Arc<dyn ScreenAwake> {
    #[cfg(target_os = "macos")]
    {
        Arc::new(Request::<macos::Assertion>::default())
    }
    #[cfg(windows)]
    {
        Arc::new(Request::<windows::PowerRequest>::default())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Arc::new(unavailable::Unavailable)
    }
}

/// A request to the system, held as long as the value lives.
#[cfg(any(target_os = "macos", windows))]
trait Token: Send + Sized {
    type Error: std::fmt::Display;

    fn ask() -> Result<Self, Self::Error>;
}

/// The only request held, if one is.
#[cfg(any(target_os = "macos", windows))]
struct Request<T>(Mutex<Option<T>>);

#[cfg(any(target_os = "macos", windows))]
impl<T> Default for Request<T> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

#[cfg(any(target_os = "macos", windows))]
impl<T> Request<T> {
    fn held(&self) -> MutexGuard<'_, Option<T>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(any(target_os = "macos", windows))]
impl<T: Token> ScreenAwake for Request<T> {
    fn hold(&self) {
        let mut held = self.held();
        if held.is_some() {
            return;
        }
        match T::ask() {
            Ok(token) => *held = Some(token),
            Err(error) => tracing::warn!("screen not kept on: {error}"),
        }
    }

    fn release(&self) {
        *self.held() = None;
    }
}
