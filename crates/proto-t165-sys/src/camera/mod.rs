//! Cameras (T165 (h)): list without opening anything, access, opening at a
//! wanted size, NV12 images in memory, closing on drop.

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows.rs"]
mod imp;
#[cfg(not(any(target_os = "macos", windows)))]
#[path = "unavailable.rs"]
mod imp;

use crate::format::CameraFormat;

pub use imp::{Camera, access, ask, list, open_settings, state};

/// Does the system let us film?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Never asked: opening a camera would ask.
    Unasked,
    Granted,
    Denied,
    /// Windows: only known by opening a camera.
    Unknown,
}

#[derive(Debug, Clone)]
pub struct CameraInfo {
    /// Stable from one list to the next, and from one launch to the next.
    pub id: String,
    pub name: String,
    pub formats: Vec<CameraFormat>,
}

/// NV12 image, without margin.
pub struct Nv12 {
    pub width: u32,
    pub height: u32,
    pub full_range: bool,
    pub data: Vec<u8>,
}

pub enum CameraEvent {
    Image(Nv12),
    /// Unplugged, taken, stopped by the system.
    Lost(String),
}

/// Four character code, readable.
pub fn code(value: u32) -> String {
    let bytes = value.to_be_bytes();
    if bytes.iter().all(u8::is_ascii_graphic) {
        bytes.iter().map(|b| char::from(*b)).collect()
    } else {
        format!("{value:#x}")
    }
}
