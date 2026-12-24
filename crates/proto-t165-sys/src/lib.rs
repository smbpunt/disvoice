//! Throwaway (T165). System facts used by the prototypes: process usage,
//! windows hidden by a full screen, cameras. No Disvoice crate here, so that
//! `cargo check -p proto-t165-sys --target x86_64-pc-windows-msvc` works on a
//! Mac.

pub mod camera;
pub mod format;
pub mod rule;
pub mod stats;
pub mod usage;
pub mod windows_facts;
