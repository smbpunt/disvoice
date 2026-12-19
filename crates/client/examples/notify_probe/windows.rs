//! Windows side: WinRT toast through `CreateToastNotifierWithId`, with the
//! application identifier registered under
//! `HKCU\Software\Classes\AppUserModelId`; `--balloon`: the notification
//! area balloon (`Shell_NotifyIconW`, `NIF_INFO`), whose click reaches the
//! icon's window. Built by the CI only; the behaviour is checked by hand
//! (`docs/v1.8/essais.md`).
//!
//! No COM activator is registered: a toast click reaches the `Activated`
//! handler while the process runs (hidden window included), and does
//! nothing once it has exited.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    NotificationSetting, ToastActivatedEventArgs, ToastFailedEventArgs, ToastNotification,
    ToastNotificationManager, ToastNotifier,
};
use windows::Win32::Foundation::{ERROR_SUCCESS, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RegDeleteTreeW, RegSetKeyValueW,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_NOSOUND, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, NIN_BALLOONHIDE, NIN_BALLOONSHOW, NIN_BALLOONTIMEOUT,
    NIN_BALLOONUSERCLICK, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    SetCurrentProcessExplicitAppUserModelID, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, IDI_APPLICATION, LoadIconW,
    MSG, PM_REMOVE, PeekMessageW, RegisterClassW, TranslateMessage, WINDOW_STYLE, WM_APP,
    WNDCLASSW, WS_EX_TOOLWINDOW,
};
use windows::core::{HSTRING, Interface, PCWSTR, w};

use crate::{COUNT, Options, WAIT, summary};

/// Application identifier of the probe (the client will use its own).
const APP_ID: &str = "Disvoice.NotifyProbe";
/// Its registry key, under `HKEY_CURRENT_USER`.
const APP_KEY: PCWSTR = w!("Software\\Classes\\AppUserModelId\\Disvoice.NotifyProbe");
/// Message the icon sends to its window.
const TRAY_MESSAGE: u32 = WM_APP + 1;
/// Identifier of the icon within its window.
const TRAY_ID: u32 = 1;
/// Class of the icon's window.
const TRAY_CLASS: PCWSTR = w!("DisvoiceNotifyProbe");

pub fn run(options: &Options) {
    // SAFETY: once, on this thread, before any WinRT call; an error only
    // means it is already initialized.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if options.balloon {
        balloon(options);
    } else if let Err(error) = toast(options) {
        println!("toast: error {error}");
    }
}

/// (a) to (d) with toasts.
fn toast(options: &Options) -> windows::core::Result<()> {
    let registered = register_app_id();
    println!("(a) app id registered: {registered}");
    let app_id = HSTRING::from(APP_ID);
    // SAFETY: a static, null-terminated identifier.
    let explicit = unsafe { SetCurrentProcessExplicitAppUserModelID(&app_id) };
    println!("(a) process app id: {explicit:?}");
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&app_id)?;
    // The Windows counterpart of the authorization state: no request,
    // the user turns notifications off in the system settings.
    println!("(a) setting: {}", setting(notifier.Setting()));

    let (sender, receiver) = mpsc::channel();
    let mut samples = Vec::with_capacity(COUNT);
    let mut errors = 0;
    for index in 0..COUNT {
        let start = Instant::now();
        match show(&notifier, index, "Message from the probe", &sender) {
            Ok(()) => samples.push(start.elapsed()),
            Err(error) => {
                errors += 1;
                println!("(b) show {index}: error {error}");
            }
        }
    }
    println!(
        "(b) show: {}, {} ok, {errors} errors",
        summary(&samples),
        samples.len()
    );
    if let Some(seconds) = options.click {
        show(&notifier, COUNT, "Click this notification", &sender)?;
        println!("(d) posted; waiting {seconds} s for a click");
        let deadline = Instant::now() + Duration::from_secs(seconds);
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match receiver.recv_timeout(left.min(WAIT)) {
                Ok(event) => println!("{event}"),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }
    // Nothing left in the Action Center, nor in the registry.
    let cleared =
        ToastNotificationManager::History().and_then(|history| history.ClearWithId(&app_id));
    println!("end: history cleared {cleared:?}");
    // SAFETY: our own key, created by `register_app_id`.
    let removed = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, APP_KEY) };
    println!("end: app id removed {}", removed == ERROR_SUCCESS);
    Ok(())
}

/// `HKCU\Software\Classes\AppUserModelId\<id>`, value `DisplayName`: the
/// name shown on the toast (an `IconUri` value, path to a `.png` or
/// `.ico`, would give its icon).
fn register_app_id() -> bool {
    let name: Vec<u16> = "Disvoice (notify_probe)"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    // SAFETY: `name` is a null-terminated UTF-16 string whose byte length
    // is given; the key is created if missing.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            APP_KEY,
            w!("DisplayName"),
            REG_SZ.0,
            Some(name.as_ptr().cast()),
            (name.len() * 2) as u32,
        )
    };
    status == ERROR_SUCCESS
}

/// Shows one silent toast; its events go to `sender`.
fn show(
    notifier: &ToastNotifier,
    index: usize,
    body: &str,
    sender: &mpsc::Sender<String>,
) -> windows::core::Result<()> {
    let xml = format!(
        "<toast launch=\"notify_probe.{index}\"><visual><binding template=\"ToastGeneric\">\
         <text>Disvoice · notify_probe</text><text>#general</text><text>{body} {}</text>\
         </binding></visual><audio silent=\"true\"/></toast>",
        index + 1
    );
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(xml))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    toast.SetTag(&HSTRING::from(index.to_string()))?;
    let activated = sender.clone();
    toast.Activated(&TypedEventHandler::<
        ToastNotification,
        windows::core::IInspectable,
    >::new(move |_, args| {
        let arguments = args
            .as_ref()
            .and_then(|args| args.cast::<ToastActivatedEventArgs>().ok())
            .and_then(|args| args.Arguments().ok())
            .unwrap_or_default();
        let _ = activated.send(format!(
            "(d) toast: activated {arguments} (thread {:?})",
            std::thread::current().id()
        ));
        Ok(())
    }))?;
    let failed = sender.clone();
    toast.Failed(
        &TypedEventHandler::<ToastNotification, ToastFailedEventArgs>::new(move |_, args| {
            let code = args
                .as_ref()
                .and_then(|args| args.ErrorCode().ok())
                .map(|code| code.0);
            let _ = failed.send(format!("toast {index}: failed {code:?}"));
            Ok(())
        }),
    )?;
    notifier.Show(&toast)
}

fn setting(setting: windows::core::Result<NotificationSetting>) -> String {
    match setting {
        Ok(NotificationSetting::Enabled) => "Enabled".to_owned(),
        Ok(NotificationSetting::DisabledForApplication) => "DisabledForApplication".to_owned(),
        Ok(NotificationSetting::DisabledForUser) => "DisabledForUser".to_owned(),
        Ok(NotificationSetting::DisabledByGroupPolicy) => "DisabledByGroupPolicy".to_owned(),
        Ok(NotificationSetting::DisabledByManifest) => "DisabledByManifest".to_owned(),
        Ok(other) => format!("unknown {}", other.0),
        Err(error) => format!("error {error}"),
    }
}

/// Fallback: balloons of a notification area icon. Their click arrives
/// as `NIN_BALLOONUSERCLICK` on the icon's window.
fn balloon(options: &Options) {
    let Some(owner) = icon_window() else {
        println!("balloon: no window");
        return;
    };
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: owner,
        uID: TRAY_ID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY_MESSAGE,
        // SAFETY: a system icon identifier, no module.
        hIcon: unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default(),
        ..NOTIFYICONDATAW::default()
    };
    copy(&mut data.szTip, "Disvoice");
    // SAFETY: `data` is a filled `NOTIFYICONDATAW` with its size.
    if !unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool() {
        println!("balloon: icon not added");
        // SAFETY: our own window.
        unsafe { DestroyWindow(owner) }.ok();
        return;
    }
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    // SAFETY: as above.
    let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &data) };

    let mut samples = Vec::with_capacity(COUNT);
    let mut errors = 0;
    for index in 0..=COUNT {
        let body = if index == COUNT {
            "Click this notification".to_owned()
        } else {
            format!("Message from the probe {}", index + 1)
        };
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND;
        copy(&mut data.szInfoTitle, "Disvoice · notify_probe");
        copy(&mut data.szInfo, &body);
        let start = Instant::now();
        // SAFETY: the icon added above.
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool() {
            samples.push(start.elapsed());
        } else {
            errors += 1;
        }
        pump(Duration::from_millis(50));
    }
    println!(
        "(b) balloon: {}, {} ok, {errors} errors",
        summary(&samples),
        samples.len()
    );
    let seconds = options.click.unwrap_or(10);
    println!("(d) waiting {seconds} s for a click on the last balloon");
    pump(Duration::from_secs(seconds));
    // SAFETY: the icon added above, and its window.
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        DestroyWindow(owner).ok();
    }
}

/// Copies `text` into a fixed, null-terminated UTF-16 field, cut if too
/// long.
fn copy(field: &mut [u16], text: &str) {
    field.fill(0);
    let room = field.len() - 1;
    for (slot, unit) in field[..room].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
    }
}

/// Hidden top-level window that receives the icon's messages.
fn icon_window() -> Option<HWND> {
    // SAFETY: handle of our own executable.
    let instance: HINSTANCE = unsafe { GetModuleHandleW(None) }.ok()?.into();
    let class = WNDCLASSW {
        lpfnWndProc: Some(icon_proc),
        hInstance: instance,
        lpszClassName: TRAY_CLASS,
        ..WNDCLASSW::default()
    };
    // SAFETY: `class` is filled and its name is static; registered once.
    if unsafe { RegisterClassW(&class) } == 0 {
        return None;
    }
    // SAFETY: the class registered above; never shown, no taskbar button.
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

/// Prints the balloon events, for the hand test.
unsafe extern "system" fn icon_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == TRAY_MESSAGE {
        match (lparam.0 as u32) & 0xFFFF {
            NIN_BALLOONSHOW => println!("balloon: shown"),
            NIN_BALLOONHIDE => println!("balloon: hidden"),
            NIN_BALLOONTIMEOUT => println!("balloon: timeout"),
            NIN_BALLOONUSERCLICK => println!("(d) balloon: clicked"),
            _ => {}
        }
        return LRESULT(0);
    }
    // SAFETY: the message is passed on as received.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Runs the message loop of this thread for `duration`.
fn pump(duration: Duration) {
    let deadline = Instant::now() + duration;
    let mut message = MSG::default();
    while Instant::now() < deadline {
        // SAFETY: `message` is a valid, writable `MSG`; messages of this
        // thread only.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            // SAFETY: a message just taken from the queue.
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
