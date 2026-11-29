//! Liste des écrans et des fenêtres partageables, construite à la main pour
//! les exemples T21 (jetable) : le sélecteur de Windows ne rend pas la
//! fenêtre choisie, dont il faut le processus pour capturer son son.

#![allow(dead_code)]

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PWSTR};

#[derive(Clone, Debug)]
pub struct Monitor {
    pub handle: HMONITOR,
    pub device: String,
    pub rect: RECT,
    pub primary: bool,
}

#[derive(Clone, Debug)]
pub struct Window {
    pub hwnd: HWND,
    pub title: String,
    pub pid: u32,
    pub exe: String,
    pub rect: RECT,
    pub minimized: bool,
}

unsafe extern "system" fn monitor_proc(
    handle: HMONITOR,
    _: HDC,
    _: *mut RECT,
    data: LPARAM,
) -> BOOL {
    // SAFETY: `data` est le `&mut Vec<Monitor>` passé par `monitors()`,
    // vivant pendant toute l'énumération ; structure de la taille annoncée.
    unsafe {
        let list = &mut *(data.0 as *mut Vec<Monitor>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(
            handle,
            (&mut info as *mut MONITORINFOEXW).cast::<MONITORINFO>(),
        )
        .as_bool()
        {
            let end = info.szDevice.iter().position(|&c| c == 0).unwrap_or(32);
            list.push(Monitor {
                handle,
                device: String::from_utf16_lossy(&info.szDevice[..end]),
                rect: info.monitorInfo.rcMonitor,
                primary: info.monitorInfo.dwFlags & 1 != 0,
            });
        }
    }
    true.into()
}

pub fn monitors() -> Vec<Monitor> {
    let mut list: Vec<Monitor> = Vec::new();
    // SAFETY: le rappel ne reçoit que ce pointeur, valide pendant l'appel.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(monitor_proc),
            LPARAM(&mut list as *mut Vec<Monitor> as isize),
        );
    }
    list
}

/// Nom de l'exécutable d'un processus (« ? » s'il n'est pas lisible).
pub fn process_exe(pid: u32) -> String {
    // SAFETY: handle ouvert en lecture limitée puis fermé ; tampon de
    // `len` caractères.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return "?".into();
        };
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let name = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .ok()
        .map(|_| String::from_utf16_lossy(&buf[..len as usize]))
        .and_then(|p| p.rsplit('\\').next().map(str::to_owned))
        .unwrap_or_else(|| "?".into());
        let _ = CloseHandle(handle);
        name
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` est le `&mut Vec<Window>` passé par `windows()` ; les
    // lectures visent une fenêtre qui existe pendant l'énumération.
    unsafe {
        let list = &mut *(data.0 as *mut Vec<Window>);
        if !IsWindowVisible(hwnd).as_bool() {
            return true.into();
        }
        // Fenêtres possédées (boîtes de dialogue) et fenêtres d'outils exclues.
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.0.is_null()) {
            return true.into();
        }
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return true.into();
        }
        // Fenêtres « masquées » par DWM (applications UWP suspendues,
        // autres bureaux virtuels).
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4).is_ok()
            && cloaked != 0
        {
            return true.into();
        }
        let mut title = [0u16; 256];
        let n = GetWindowTextW(hwnd, &mut title);
        if n <= 0 {
            return true.into();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        list.push(Window {
            hwnd,
            title: String::from_utf16_lossy(&title[..n as usize]),
            pid,
            exe: process_exe(pid),
            rect,
            minimized: IsIconic(hwnd).as_bool(),
        });
    }
    true.into()
}

pub fn windows() -> Vec<Window> {
    let mut list: Vec<Window> = Vec::new();
    // SAFETY: le rappel ne reçoit que ce pointeur, valide pendant l'appel.
    unsafe {
        let _ = EnumWindows(
            Some(window_proc),
            LPARAM(&mut list as *mut Vec<Window> as isize),
        );
    }
    let me = std::process::id();
    list.retain(|w| w.pid != me);
    list
}
