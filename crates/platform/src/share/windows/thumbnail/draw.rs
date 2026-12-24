//! GDI drawing of the pictures: a screen, a window, an icon, in a bitmap
//! in memory. Every object is created, used and freed by one call, on one
//! thread.

use disvoice_client_core::media::{SourceImage, THUMBNAIL_BOX};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, GetDC, HALFTONE, HBITMAP, HDC, HGDIOBJ, ReleaseDC, SRCCOPY,
    SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::HiDpi::{GetWindowDpiAwarenessContext, SetThreadDpiAwarenessContext};
use windows::Win32::UI::Shell::ExtractIconExW;
use windows::Win32::UI::WindowsAndMessaging::{
    DI_NORMAL, DestroyIcon, DrawIconEx, GetSystemMetrics, GetWindowRect, HICON, IsHungAppWindow,
    IsIconic, PW_RENDERFULLCONTENT, SM_CXICON,
};
use windows::core::HSTRING;

use super::super::picker::{RawMonitor, process_path};
use super::{Edges, make_opaque, restore_icon, thumbnail_size, visible_part};

/// Largest side of a window drawn in memory: beyond the largest desktops,
/// its size makes no sense.
const MAX_SIDE: u32 = 16_384;

/// Bitmap in memory, 32 bits per pixel, first row at the top.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    /// Bitmap the context came with, put back before freeing.
    initial: HGDIOBJ,
    pixels: *mut u8,
    size: (u32, u32),
}

impl Canvas {
    /// Empty bitmap; `None` if the size makes no sense or memory lacks.
    fn new((width, height): (u32, u32)) -> Option<Self> {
        let sides = 1..=MAX_SIDE;
        if !sides.contains(&width) || !sides.contains(&height) {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                // Negative: first row at the top.
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        let mut pixels = std::ptr::null_mut();
        // SAFETY: `info` describes the bitmap and outlives the call, which
        // writes the address of the pixels; the context is freed here on
        // failure, by `Drop` otherwise.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let created = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut pixels, None, 0);
            let Some(bitmap) = created.ok().filter(|_| !pixels.is_null()) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let initial = SelectObject(dc, bitmap.into());
            Some(Self {
                dc,
                bitmap,
                initial,
                pixels: pixels.cast(),
                size: (width, height),
            })
        }
    }

    /// Copy of the pixels.
    fn read(&self) -> Vec<u8> {
        let length = self.size.0 as usize * self.size.1 as usize * 4;
        // SAFETY: the bitmap, alive as long as `self`, holds `length` bytes
        // (rows of 32-bit pixels have no padding); `GdiFlush` ends the
        // drawings of this thread, the only one to draw in it.
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.pixels, length).to_vec()
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: objects created by `new`, freed once, the bitmap after
        // having left the context.
        unsafe {
            SelectObject(self.dc, self.initial);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Reduced copy of a part (left, top, width, height) of `source`.
fn reduced(source: HDC, (left, top, width, height): (i32, i32, i32, i32)) -> Option<SourceImage> {
    let part = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    let size = thumbnail_size(part, THUMBNAIL_BOX);
    let canvas = Canvas::new(size)?;
    // SAFETY: two live contexts; the system bounds the copy to them.
    let copied = unsafe {
        // Averages the pixels; asks for the brush origin to be set.
        SetStretchBltMode(canvas.dc, HALFTONE);
        let _ = SetBrushOrgEx(canvas.dc, 0, 0, None);
        StretchBlt(
            canvas.dc,
            0,
            0,
            size.0 as i32,
            size.1 as i32,
            Some(source),
            left,
            top,
            width,
            height,
            SRCCOPY,
        )
    };
    if !copied.as_bool() {
        return None;
    }
    let mut pixels = canvas.read();
    make_opaque(&mut pixels);
    SourceImage::new(size.0, size.1, pixels).ok()
}

/// Thumbnail of a screen, `None` if the desktop cannot be read (locked
/// session).
pub(super) fn screen(monitor: &RawMonitor) -> Option<SourceImage> {
    // SAFETY: context of the whole desktop, given back below.
    let desktop = unsafe { GetDC(None) };
    if desktop.is_invalid() {
        return None;
    }
    let part = (monitor.left, monitor.top, monitor.width, monitor.height);
    let image = reduced(desktop, part);
    // SAFETY: context obtained above, on this thread, no longer used.
    unsafe { ReleaseDC(None, desktop) };
    image
}

fn edges(rect: RECT) -> Edges {
    (rect.left, rect.top, rect.right, rect.bottom)
}

/// Frame of a window as the system shows it, without its invisible borders.
fn shown_frame(hwnd: HWND) -> Option<Edges> {
    let mut frame = RECT::default();
    // SAFETY: the attribute is a `RECT`, written into a local of its size.
    let read = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut frame).cast(),
            size_of::<RECT>() as u32,
        )
    };
    read.is_ok().then(|| edges(frame))
}

/// Rectangle of a window, in the pixels of the calling thread's scale.
fn bounds(hwnd: HWND) -> Option<Edges> {
    let mut rect = RECT::default();
    // SAFETY: a closed window makes the call fail; the rectangle is a local.
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    Some(edges(rect))
}

/// Thumbnail of a window, `None` if it cannot be drawn. Waits for its
/// application: a frozen one blocks the calling thread, which must serve
/// for this window only (it takes its scale).
pub(super) fn window(hwnd: isize) -> Option<SourceImage> {
    let hwnd = HWND(hwnd as *mut _);
    // SAFETY: both accept any value.
    if unsafe { IsIconic(hwnd).as_bool() || IsHungAppWindow(hwnd).as_bool() } {
        return None;
    }
    // The frame is given in the pixels of the screen, to be compared with
    // the rectangle read before the thread changes its scale.
    let shown = bounds(hwnd)?;
    let frame = shown_frame(hwnd).unwrap_or(shown);
    // SAFETY: a context given by the system; refused (closed window), it
    // changes nothing. The thread ends after this drawing.
    unsafe { SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(hwnd)) };
    let own = bounds(hwnd)?;
    let size = (
        u32::try_from(own.2 - own.0).ok()?,
        u32::try_from(own.3 - own.1).ok()?,
    );
    let canvas = Canvas::new(size)?;
    // SAFETY: draws into the live context of the canvas, as large as the
    // window.
    let drawn = unsafe { PrintWindow(hwnd, canvas.dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)) };
    if !drawn.as_bool() {
        return None;
    }
    reduced(canvas.dc, visible_part(shown, frame, size))
}

/// Icon of a process's executable.
pub(super) fn icon(pid: u32) -> Option<SourceImage> {
    icon_of(&process_path(pid)?)
}

/// First icon of the executable at `path`.
pub(super) fn icon_of(path: &str) -> Option<SourceImage> {
    let path = HSTRING::from(path);
    let mut icon = HICON::default();
    // SAFETY: null-terminated path; one icon asked for, written into a
    // local.
    unsafe { ExtractIconExW(&path, 0, Some(&mut icon), None, 1) };
    if icon.is_invalid() {
        return None;
    }
    let image = drawn_icon(icon);
    // SAFETY: icon created for us by `ExtractIconExW`, no longer used.
    let _ = unsafe { DestroyIcon(icon) };
    image
}

/// Pixels of an icon, at the system's usual size.
fn drawn_icon(icon: HICON) -> Option<SourceImage> {
    // SAFETY: plain reading of a system setting.
    let side = unsafe { GetSystemMetrics(SM_CXICON) };
    let size = (u32::try_from(side).ok()?, u32::try_from(side).ok()?);
    let canvas = Canvas::new(size)?;
    // SAFETY: live icon and context.
    unsafe { DrawIconEx(canvas.dc, 0, 0, icon, side, side, 0, None, DI_NORMAL) }.ok()?;
    let mut pixels = canvas.read();
    restore_icon(&mut pixels);
    SourceImage::new(size.0, size.1, pixels).ok()
}
