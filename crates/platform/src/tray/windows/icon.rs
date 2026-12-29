//! The `HICON`s of the client: drawn from a picture, or read from the exe.
//! Each one is freed when dropped.

use disvoice_client_core::desktop::TrayVoice;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, DestroyIcon, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, SM_CXSMICON,
};
use windows::core::PCWSTR;

use super::super::canvas::Picture;
use super::super::picture;

/// Identifier of Disvoice's icon in the exe (`crates/client/windows`).
const EXE_ICON: usize = 1;

/// Side of a small icon at 100 %, should the system not tell.
const SMALL: usize = 16;

/// An icon of ours, freed when dropped. The shell and the taskbar copy the
/// icons they are given: one can be dropped once the call has returned.
pub(crate) struct OwnedIcon(HICON);

impl OwnedIcon {
    /// Draws `picture`; `None` if the system refuses.
    pub(crate) fn draw(picture: &Picture) -> Option<Self> {
        let side = i32::try_from(picture.side()).ok()?;
        let colours = picture.bgra();
        // Opaque mask: the alpha of the colours gives the transparency. Its
        // rows end on a whole number of 16-bit words.
        let mask = vec![0u8; picture.side().div_ceil(16) * 2 * picture.side()];
        // SAFETY: `colours` holds `side` × `side` 32-bit pixels, top row
        // first, and `mask` as many rows of one bit per pixel, as
        // `CreateIcon` reads them; both outlive the call, which copies them.
        // The icon is new, and owned by the value returned.
        unsafe { CreateIcon(None, side, side, 1, 32, mask.as_ptr(), colours.as_ptr()) }
            .ok()
            .map(Self)
    }

    /// Disvoice's icon, from the exe, `side` pixels wide; `None` without it
    /// (the exe of a test).
    fn of_exe(side: usize) -> Option<Self> {
        let side = i32::try_from(side).ok()?;
        // SAFETY: handle of our own executable, never unloaded.
        let exe = unsafe { GetModuleHandleW(None) }.ok()?;
        // SAFETY: the name is an identifier below 65536, which the function
        // takes in place of a pointer and never reads through. Without
        // `LR_SHARED`, the icon is a new one, ours to free.
        let loaded = unsafe {
            LoadImageW(
                Some(exe.into()),
                PCWSTR(EXE_ICON as *const u16),
                IMAGE_ICON,
                side,
                side,
                LR_DEFAULTCOLOR,
            )
        };
        loaded.ok().map(|image| Self(HICON(image.0)))
    }

    /// The icon near the clock for `voice` (F351): its circle in voice, the
    /// icon of Disvoice out of voice, or its logo drawn if the exe has none.
    pub(super) fn of_voice(voice: TrayVoice, side: usize) -> Option<Self> {
        match picture::circle(voice, side) {
            Some(circle) => Self::draw(&circle),
            None => Self::of_exe(side).or_else(|| Self::draw(&picture::logo(side, picture::GREY))),
        }
    }

    /// The handle, valid while this value lives.
    pub(crate) fn handle(&self) -> HICON {
        self.0
    }
}

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        // SAFETY: an icon created for this value alone (never a shared
        // one), freed once.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

/// Side of the icons near the clock, in pixels, at the present scale of the
/// main screen, which holds the notification area.
pub(super) fn small_side() -> usize {
    let (mut dpi, mut vertical) = (0, 0);
    // SAFETY: no pointer; the main screen when the point is on none.
    let screen = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    // SAFETY: `screen` was just given by the system (gone since, the call
    // fails); both results are written to locals of this function.
    if unsafe { GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical) }.is_err() {
        return SMALL;
    }
    // SAFETY: plain values in, a plain value out; 0 if refused.
    let side = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) };
    usize::try_from(side)
        .ok()
        .filter(|&side| side > 0)
        .unwrap_or(SMALL)
}
