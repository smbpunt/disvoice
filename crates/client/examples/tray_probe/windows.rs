//! Windows side: `Shell_NotifyIconW`, the GPUI window's `HWND`,
//! `ITaskbarList3::SetOverlayIcon` and the `Run` key. Built by the CI
//! only; the behaviour is checked by hand (`docs/v1.8/essais.md`).
//!
//! `--minimize`: the window is minimized instead of hidden (fallback if a
//! hidden window cannot be brought back).

use std::ffi::c_void;
use std::time::{Duration, Instant};

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{
    ERROR_SUCCESS, FILETIME, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WIN32_ERROR, WPARAM,
};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::Shell::{
    ITaskbarList3, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW, TaskbarList,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GetMenuItemCount, GetWindowRect, HICON, IDI_APPLICATION, IDI_ERROR, IDI_INFORMATION,
    IDI_WARNING, IsIconic, IsWindowVisible, LoadIconW, MF_SEPARATOR, MF_STRING, RegisterClassW,
    SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SendMessageW, SetForegroundWindow, ShowWindow,
    WINDOW_STYLE, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WNDCLASSW, WS_EX_TOOLWINDOW,
};
use windows::core::{PCWSTR, w};

/// Message the icon sends to its window.
const TRAY_MESSAGE: u32 = WM_APP + 1;
/// Identifier of the icon within its window.
const TRAY_ID: u32 = 1;
/// Class of the icon's window.
const TRAY_CLASS: PCWSTR = w!("DisvoiceTrayProbe");
/// Value of the `Run` key.
const RUN_VALUE: PCWSTR = w!("DisvoiceTrayProbe");
/// `Run` key of the session.
const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

/// Menu of the icon (spec § 4), built then destroyed: on Windows it is
/// built when the icon is right-clicked.
const MENU: [&str; 8] = [
    "Open Disvoice",
    "Mute microphone",
    "Mute sound",
    "Online",
    "Away",
    "Do not disturb",
    "Invisible",
    "Quit",
];

/// Null-terminated UTF-16.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The notification area icon, its hidden window and its four icons.
pub struct Tray {
    data: NOTIFYICONDATAW,
    icons: [HICON; 4],
    owner: HWND,
}

impl Tray {
    pub fn create() -> Option<Self> {
        // Stock icons stand in for the client's own (out of voice, in
        // voice, microphone muted, sound muted).
        let icons = [IDI_APPLICATION, IDI_INFORMATION, IDI_WARNING, IDI_ERROR]
            // SAFETY: system icon identifiers, no module.
            .map(|id| unsafe { LoadIconW(None, id) }.unwrap_or_default());
        let owner = icon_window()?;
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: owner,
            uID: TRAY_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY_MESSAGE,
            hIcon: icons[0],
            ..NOTIFYICONDATAW::default()
        };
        for (slot, unit) in data.szTip.iter_mut().zip("Disvoice".encode_utf16()) {
            *slot = unit;
        }
        // SAFETY: `data` is a filled `NOTIFYICONDATAW` with its size.
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool() {
            // SAFETY: our own window, created above.
            unsafe { DestroyWindow(owner) }.ok();
            return None;
        }
        // Version 4: the event is in the low word of `lParam`, the
        // left click arrives as `NIN_SELECT`.
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        // SAFETY: as above.
        let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &data) };
        Some(Self { data, icons, owner })
    }

    pub fn build_menu(&mut self) -> bool {
        // SAFETY: a new empty menu, destroyed below.
        let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
            return false;
        };
        let mut built = true;
        for (index, title) in MENU.iter().enumerate() {
            if index == 3 || index == 7 {
                // SAFETY: `menu` is the menu created above.
                built &= unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) }.is_ok();
            }
            let title = wide(title);
            // SAFETY: `menu` is valid; `title` is null-terminated and lives
            // until the call returns (the menu copies it).
            built &=
                unsafe { AppendMenuW(menu, MF_STRING, index + 1, PCWSTR(title.as_ptr())) }.is_ok();
        }
        // SAFETY: `menu` is valid.
        let count = unsafe { GetMenuItemCount(Some(menu)) };
        // SAFETY: `menu` is ours and shown nowhere.
        unsafe { DestroyMenu(menu) }.ok();
        built && count == MENU.len() as i32 + 2
    }

    pub fn set_state(&mut self, state: usize) -> bool {
        self.data.uFlags = NIF_ICON;
        self.data.hIcon = self.icons[state % self.icons.len()];
        // SAFETY: `data` is the one given to `NIM_ADD`.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) }.as_bool()
    }

    /// No visibility of its own: the icon may sit in the overflow area.
    pub fn is_visible(&self) -> bool {
        true
    }

    pub fn remove(self) {
        // SAFETY: the icon added by `create`, and its window.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
            DestroyWindow(self.owner).ok();
        }
    }
}

/// Hidden top-level window that receives the icon's messages. Not a
/// message-only window (`HWND_MESSAGE`): those miss the `TaskbarCreated`
/// broadcast sent when Explorer restarts, after which the icon must be
/// added again.
fn icon_window() -> Option<HWND> {
    // SAFETY: handle of our own executable.
    let instance: HINSTANCE = unsafe { GetModuleHandleW(None) }.ok()?.into();
    let class = WNDCLASSW {
        lpfnWndProc: Some(icon_proc),
        hInstance: instance,
        lpszClassName: TRAY_CLASS,
        ..WNDCLASSW::default()
    };
    // SAFETY: `class` is filled and its name is static; registered once
    // per run of the probe.
    if unsafe { RegisterClassW(&class) } == 0 {
        return None;
    }
    // SAFETY: the class registered above; never shown (no `WS_VISIBLE`),
    // no taskbar button (`WS_EX_TOOLWINDOW`).
    unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            TRAY_CLASS,
            w!(""),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
    .ok()
}

/// Prints the icon's clicks, for the hand test.
unsafe extern "system" fn icon_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == TRAY_MESSAGE {
        match (lparam.0 as u32) & 0xFFFF {
            NIN_SELECT => println!("icon: click"),
            WM_CONTEXTMENU => println!("icon: menu"),
            _ => {}
        }
        return LRESULT(0);
    }
    // SAFETY: the message is passed on as received.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// The `HWND` of a GPUI window.
#[derive(Clone)]
pub struct NativeWindow {
    window: HWND,
    minimize: bool,
}

/// Window rectangle and its monitor.
#[derive(Debug, PartialEq)]
pub struct Placement {
    rect: (i32, i32, i32, i32),
    monitor: usize,
}

impl NativeWindow {
    pub fn of(window: &Window) -> Option<Self> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return None;
        };
        Some(Self {
            window: HWND(handle.hwnd.get() as *mut c_void),
            minimize: std::env::args().any(|arg| arg == "--minimize"),
        })
    }

    /// What the close button does: `WM_CLOSE`, which runs
    /// `on_window_should_close`. No input event is made.
    pub fn request_close(&self) {
        // SAFETY: GPUI's window, alive; same thread.
        unsafe { SendMessageW(self.window, WM_CLOSE, None, None) };
    }

    pub fn hide(&self) {
        let command = if self.minimize { SW_MINIMIZE } else { SW_HIDE };
        // SAFETY: GPUI's window, alive.
        let _ = unsafe { ShowWindow(self.window, command) };
    }

    pub fn reopen(&self) {
        // SAFETY: GPUI's window, alive.
        unsafe {
            let command = if IsIconic(self.window).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            };
            let _ = ShowWindow(self.window, command);
            let _ = SetForegroundWindow(self.window);
        }
    }

    pub fn is_shown(&self) -> bool {
        // SAFETY: GPUI's window, alive.
        unsafe { IsWindowVisible(self.window).as_bool() && !IsIconic(self.window).as_bool() }
    }

    pub fn placement(&self) -> Placement {
        let mut rect = RECT::default();
        // SAFETY: GPUI's window, alive; `rect` is writable.
        unsafe { GetWindowRect(self.window, &mut rect) }.ok();
        // SAFETY: as above.
        let monitor = unsafe { MonitorFromWindow(self.window, MONITOR_DEFAULTTONEAREST) };
        Placement {
            rect: (rect.left, rect.top, rect.right, rect.bottom),
            monitor: monitor.0 as usize,
        }
    }
}

/// Processor time used by the whole process, user and kernel.
pub fn cpu_time() -> Duration {
    let mut times = [FILETIME::default(); 4];
    let [creation, exit, kernel, user] = &mut times;
    // SAFETY: pseudo-handle of this process; four writable `FILETIME`s.
    if unsafe { GetProcessTimes(GetCurrentProcess(), creation, exit, kernel, user) }.is_err() {
        return Duration::ZERO;
    }
    let ticks =
        |time: &FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    // 100 ns ticks.
    Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

/// Overlay of the window's taskbar button. Stock icons stand in for the
/// drawn count; nothing reads an overlay back. The button only exists
/// while the window is shown or minimized.
pub struct Badge {
    list: ITaskbarList3,
    window: HWND,
    icons: [HICON; 3],
}

impl Badge {
    pub fn new(window: &NativeWindow) -> Option<Self> {
        // SAFETY: GPUI already joined this thread to a single-threaded
        // apartment (`OleInitialize`); this call then only returns
        // `S_FALSE`.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        // SAFETY: the shell's taskbar object, in process.
        let list: ITaskbarList3 =
            unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) }.ok()?;
        // SAFETY: `list` is a valid `ITaskbarList3`.
        unsafe { list.HrInit() }.ok()?;
        let icons = [IDI_INFORMATION, IDI_WARNING, IDI_APPLICATION]
            // SAFETY: system icon identifiers, no module.
            .map(|id| unsafe { LoadIconW(None, id) }.unwrap_or_default());
        Some(Self {
            list,
            window: window.window,
            icons,
        })
    }

    pub fn set(&self, label: Option<&str>) -> bool {
        let icon = match label {
            None => HICON::default(),
            Some("99+") => self.icons[1],
            Some("•") => self.icons[2],
            Some(_) => self.icons[0],
        };
        let description = wide(label.unwrap_or(""));
        // SAFETY: GPUI's window; `description` is null-terminated and
        // outlives the call; a null icon removes the overlay.
        unsafe {
            self.list
                .SetOverlayIcon(self.window, icon, PCWSTR(description.as_ptr()))
        }
        .is_ok()
    }

    pub fn read(&self) -> Option<Option<String>> {
        None
    }
}

/// (e) `Run` key of the session: read, write, read, delete, read.
pub fn login_item() {
    let Ok(exe) = std::env::current_exe() else {
        println!("(e) executable path unknown");
        return;
    };
    let command = format!("\"{}\" --minimized", exe.display());
    let mut key = HKEY::default();
    // SAFETY: the `Run` key always exists; `key` is writable.
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            None,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &mut key,
        )
    };
    if opened != ERROR_SUCCESS {
        println!("(e) Run key: {opened:?}");
        return;
    }
    println!("(e) state before: {:?}", read_run(key));
    let bytes: Vec<u8> = wide(&command)
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    let start = Instant::now();
    // SAFETY: `key` is open for writing; `bytes` is a null-terminated
    // UTF-16 string, as `REG_SZ` expects.
    let written = unsafe { RegSetValueExW(key, RUN_VALUE, None, REG_SZ, Some(&bytes)) };
    println!(
        "(e) register: {} in {:.3} ms, state {:?}",
        result(written),
        start.elapsed().as_secs_f64() * 1000.0,
        read_run(key),
    );
    let start = Instant::now();
    // SAFETY: `key` is open for writing.
    let deleted = unsafe { RegDeleteValueW(key, RUN_VALUE) };
    println!(
        "(e) unregister: {} in {:.3} ms, state {:?}",
        result(deleted),
        start.elapsed().as_secs_f64() * 1000.0,
        read_run(key),
    );
    // SAFETY: `key` was opened above.
    let _ = unsafe { RegCloseKey(key) };
}

fn result(status: WIN32_ERROR) -> String {
    if status == ERROR_SUCCESS {
        "ok".to_owned()
    } else {
        format!("error {status:?}")
    }
}

/// The probe's `Run` value, if any.
fn read_run(key: HKEY) -> Option<String> {
    let mut size = 0u32;
    // SAFETY: `key` is open for reading; size query only.
    let status = unsafe { RegQueryValueExW(key, RUN_VALUE, None, None, None, Some(&mut size)) };
    if status != ERROR_SUCCESS {
        return None;
    }
    let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
    // SAFETY: `buffer` holds `size` bytes.
    let status = unsafe {
        RegQueryValueExW(
            key,
            RUN_VALUE,
            None,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let text = String::from_utf16_lossy(&buffer);
    Some(text.trim_end_matches('\0').to_owned())
}
