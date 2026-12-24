//! Enumeration of screens and windows by the system, translated into
//! [`RawMonitor`] and [`RawWindow`]; sorting and filtering are in
//! `picker.rs`.

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetShellWindow, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
    MONITORINFOF_PRIMARY, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PWSTR};

use super::{RawMonitor, RawWindow, is_system_class};

/// Characters read from a window title.
const TITLE_CHARS: usize = 256;

/// Characters read from a class name (256 at most according to Win32).
const CLASS_CHARS: usize = 257;

/// Characters of an executable path (long paths included).
const PATH_CHARS: usize = 1024;

/// `EnumDisplayMonitors` callback.
unsafe extern "system" fn on_monitor(handle: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the `&mut Vec<RawMonitor>` of `monitors()`, alive
    // and not shared during the whole enumeration (synchronous call);
    // `MONITORINFOEXW` starts with a `MONITORINFO` whose `cbSize` announces
    // the full size.
    unsafe {
        let list = &mut *(data.0 as *mut Vec<RawMonitor>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let info_ptr = (&raw mut info).cast::<MONITORINFO>();
        if GetMonitorInfoW(handle, info_ptr).as_bool() {
            let device = &info.szDevice;
            let end = device.iter().position(|&c| c == 0).unwrap_or(device.len());
            let rect = info.monitorInfo.rcMonitor;
            list.push(RawMonitor {
                handle: handle.0 as isize,
                device: String::from_utf16_lossy(&device[..end]),
                left: rect.left,
                top: rect.top,
                width: rect.right - rect.left,
                height: rect.bottom - rect.top,
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
    }
    true.into()
}

/// Connected screens (empty list if the system returns none).
pub(in crate::share::windows) fn monitors() -> Vec<RawMonitor> {
    let mut list: Vec<RawMonitor> = Vec::new();
    // SAFETY: the callback only receives this pointer, valid during the whole
    // synchronous call.
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(on_monitor),
            LPARAM((&raw mut list) as isize),
        )
    };
    list
}

/// Path of a process's executable, `None` if it is unreadable
/// (protected process, of another user).
pub(in crate::share::windows) fn process_path(pid: u32) -> Option<String> {
    // SAFETY: handle opened with limited read access, closed once before
    // handing control back; local buffer of `length` characters.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; PATH_CHARS];
        let mut length = buffer.len() as u32;
        let read = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        read.ok()?;
        let path = &buffer[..(length as usize).min(buffer.len())];
        Some(String::from_utf16_lossy(path))
    }
}

/// Name of a process's executable, without its folder.
fn process_name(pid: u32) -> Option<String> {
    let path = process_path(pid)?;
    path.rsplit('\\').next().map(str::to_owned)
}

/// Reads a top-level window.
///
/// # Safety
///
/// `hwnd` is a window returned by `EnumWindows` during the enumeration.
unsafe fn read_window(hwnd: HWND) -> RawWindow {
    // SAFETY: reads on an existing window (caller's guarantee),
    // in local buffers of the announced size.
    unsafe {
        let mut title = [0u16; TITLE_CHARS];
        let length = usize::try_from(GetWindowTextW(hwnd, &mut title)).unwrap_or(0);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        let mut cloaked = 0u32;
        let cloaked = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0;
        let mut class = [0u16; CLASS_CHARS];
        let class_length = usize::try_from(GetClassNameW(hwnd, &mut class)).unwrap_or(0);
        let class = String::from_utf16_lossy(&class[..class_length.min(CLASS_CHARS)]);
        RawWindow {
            hwnd: hwnd.0 as isize,
            title: String::from_utf16_lossy(&title[..length.min(TITLE_CHARS)]),
            pid,
            exe: None,
            visible: IsWindowVisible(hwnd).as_bool(),
            tool: GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0,
            owned: GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.0.is_null()),
            cloaked,
            system: hwnd == GetShellWindow() || is_system_class(&class),
            minimized: IsIconic(hwnd).as_bool(),
            width: rect.right - rect.left,
            height: rect.bottom - rect.top,
        }
    }
}

/// `EnumWindows` callback.
unsafe extern "system" fn on_window(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the `&mut Vec<RawWindow>` of `windows()`, alive and
    // not shared during the enumeration; `hwnd` comes from `EnumWindows`.
    unsafe {
        let list = &mut *(data.0 as *mut Vec<RawWindow>);
        list.push(read_window(hwnd));
    }
    true.into()
}

/// Top-level windows, in stacking order, with the name of
/// their executable (read only for visible windows).
pub(in crate::share::windows) fn windows() -> Vec<RawWindow> {
    let mut list: Vec<RawWindow> = Vec::new();
    // SAFETY: the callback only receives this pointer, valid during the whole
    // synchronous call.
    let _ = unsafe { EnumWindows(Some(on_window), LPARAM((&raw mut list) as isize)) };
    for window in list.iter_mut().filter(|window| window.visible) {
        window.exe = process_name(window.pid);
    }
    list
}

/// Is window `hwnd` minimised in the taskbar?
pub(in crate::share::windows) fn is_minimized(hwnd: isize) -> bool {
    // SAFETY: `IsIconic` accepts any value.
    unsafe { IsIconic(HWND(hwnd as *mut _)) }.as_bool()
}

/// Does window `hwnd` still exist, and does it still belong to
/// process `pid` (a handle may be reused)?
pub(in crate::share::windows) fn window_exists(hwnd: isize, pid: u32) -> bool {
    let hwnd = HWND(hwnd as *mut _);
    // SAFETY: `IsWindow` accepts any value; the read of the process
    // is only done on an existing window.
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        owner == pid
    }
}
