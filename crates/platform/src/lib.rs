//! Code specific to each system (F129): push-to-talk key and
//! global shortcuts ([`input`]), `disvoice://` URL scheme and single instance ([`url`]),
//! and, with the `share` feature, screen sharing (`share`: picker,
//! capture, sound, video encoder and decoder), and the system idle reading
//! of the automatic "Away" ([`idle`]). On macOS only,
//! window dragging by its drawn title bar (`window`).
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

pub mod idle;
pub mod input;
#[cfg(feature = "share")]
pub mod share;
pub mod url;
#[cfg(target_os = "macos")]
pub mod window;
