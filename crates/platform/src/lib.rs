//! Code specific to each system (F129): push-to-talk key and
//! global shortcuts ([`input`]), `disvoice://` URL scheme and single instance ([`url`]),
//! and, with the `share` feature, screen sharing (`share`: picker,
//! capture, sound, video encoder and decoder), the cameras (`camera`) and
//! the player of the YouTube videos (`player`),
//! and the system idle reading
//! of the automatic "Away" ([`idle`]). The icon near the clock ([`tray`]),
//! the application badge ([`badge`]), the launch at session start
//! ([`autostart`]) and the main window hidden and brought back
//! ([`window`], with, on macOS only, its move by the drawn title bar),
//! the system's "Do not disturb" mode ([`quiet`]), the screen kept on
//! ([`awake`]) and the request for fewer animations ([`motion`]).
//!
//! One file per system (`macos`, `windows`) and an "unavailable"
//! implementation for the others: the Linux client is not developed,
//! but it compiles and reports these functions as unavailable. The key
//! contract ([`InputListener`](disvoice_client_core::InputListener)), its
//! test fake and the link parsing live in `disvoice-client-core`.
//! Only the system calls and the pure translation of its codes (key
//! table, effect of a received event) remain here, tested without
//! hardware. The only place in the workspace where `unsafe` is allowed, each block
//! justified by a `SAFETY` comment.

#![warn(missing_docs)]
#![deny(clippy::undocumented_unsafe_blocks)]

pub mod autostart;
pub mod awake;
pub mod badge;
#[cfg(feature = "share")]
pub mod camera;
#[cfg(windows)]
mod com;
pub mod idle;
pub mod input;
pub mod motion;
pub mod notify;
#[cfg(feature = "share")]
pub mod player;
pub mod quiet;
#[cfg(any(target_os = "macos", windows))]
mod settings_page;
#[cfg(feature = "share")]
pub mod share;
pub mod tray;
pub mod url;
pub mod window;
