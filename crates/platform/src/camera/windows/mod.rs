//! Cameras of Windows, through Media Foundation loaded at run time
//! (`library`): without it (N editions), there is no camera to offer, and the
//! client starts all the same.
//!
//! Listing (`devices`) and following the list (`follow`) open nothing. Only
//! [`CameraSource::start`] does (`capture`), on a thread of its own that owns
//! every object of the camera (`reader`, `stream`) until it is off. Windows asks the user
//! nothing: a refusal set in its settings is only told by an opening.
//!
//! What the reader says about its formats, colours (`formats`) and dates
//! (`dates`) is interpreted by pure functions, tested on every system.

// Outside Windows, only the pure rules are compiled (for their tests).
#![cfg_attr(not(windows), allow(dead_code))]

mod dates;
mod formats;

#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod devices;
#[cfg(windows)]
mod failure;
#[cfg(windows)]
mod follow;
#[cfg(windows)]
mod library;
#[cfg(windows)]
mod reader;
#[cfg(windows)]
mod stream;
#[cfg(windows)]
mod system;
#[cfg(all(test, windows))]
mod tests;

#[cfg(windows)]
pub(super) use system::system;
