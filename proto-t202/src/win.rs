//! The player on Windows: WebView2, child of gpui's window, or in an owned
//! window that follows it. No callback touches gpui: all goes by a channel.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use anyhow::{Context as _, Result};
use async_channel::Sender;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SHCreateMemStream, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface as _, PCWSTR, PWSTR, w};

use crate::{ORIGIN, Open, PAGE};

struct Inner {
    client: HWND,
    /// The owned window, in that mode.
    popup: Option<HWND>,
    tx: Sender<String>,
    place: Cell<(i32, i32, i32, i32)>,
    visible: Cell<bool>,
    closed: Cell<bool>,
    env: RefCell<Option<ICoreWebView2Environment>>,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    web: RefCell<Option<ICoreWebView2>>,
    pids: RefCell<Vec<(String, i32)>>,
}

thread_local! { static FOLLOW: RefCell<HashMap<isize, Rc<Inner>>> = RefCell::default(); }

fn note(tx: &Sender<String>, m: String) { let _ = tx.try_send(serde_json::json!({"k": "host", "m": m}).to_string()); }

/// Messages of gpui's window, seen before gpui.
unsafe extern "system" fn watch(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let inner = FOLLOW.with_borrow(|f| f.get(&(hwnd.0 as isize)).cloned());
    let answer = unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
    if let Some(i) = inner {
        match msg {
            WM_WINDOWPOSCHANGED | WM_MOVE | WM_SIZE | WM_DPICHANGED => i.put(),
            WM_LBUTTONDOWN => {
                let before = unsafe { GetFocus() };
                note(&i.tx, format!("click in the client: focus was {}", if before == hwnd { "client" } else { "elsewhere" }));
                if before != hwnd { let _ = unsafe { SetFocus(Some(hwnd)) }; }
            }
            _ => {}
        }
    }
    answer
}

impl Inner {
    fn put(&self) {
        let (x, y, w, h) = self.place.get();
        let c = self.controller.borrow().clone();
        unsafe {
            if let Some(p) = self.popup {
                let mut at = POINT { x, y };
                let _ = ClientToScreen(self.client, &mut at);
                let _ = SetWindowPos(p, None, at.x, at.y, w, h, SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER);
                if let Some(c) = &c { let _ = c.SetBounds(RECT { left: 0, top: 0, right: w, bottom: h }); }
            } else if let Some(c) = &c {
                let _ = c.SetBounds(RECT { left: x, top: y, right: x + w, bottom: y + h });
            }
            if let Some(c) = &c { let _ = c.NotifyParentWindowPositionChanged(); }
        }
    }
    fn show(&self) {
        let on = self.visible.get();
        unsafe {
            if let Some(p) = self.popup { let _ = ShowWindow(p, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }); }
            if let Some(c) = &*self.controller.borrow() { let _ = c.SetIsVisible(on); }
        }
    }
}

pub struct Player { inner: Rc<Inner>, folder: PathBuf }

/// Version of the system's WebView2, if it is there.
pub fn webview2_version() -> Option<String> {
    let mut v = PWSTR::null();
    unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut v) }.ok()?;
    let v = CoTaskMemPWSTR::from(v).to_string();
    (!v.is_empty()).then_some(v)
}

fn args_to_string(f: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> String {
    let mut s = PWSTR::null();
    if f(&mut s).is_err() { return String::new(); }
    CoTaskMemPWSTR::from(s).to_string()
}

impl Player {
    pub fn open(window: &gpui::Window, o: &Open, tx: Sender<String>) -> Result<Self> {
        webview2_version().context("WebView2 is not installed")?;
        let RawWindowHandle::Win32(h) = HasWindowHandle::window_handle(window).map_err(|e| anyhow::anyhow!("{e}"))?.as_raw() else { anyhow::bail!("not Win32") };
        let client = HWND(h.hwnd.get() as *mut _);
        let popup = if o.owned {
            unsafe {
                let module = GetModuleHandleW(None)?;
                let class = WNDCLASSW { lpfnWndProc: Some(plain), hInstance: module.into(), lpszClassName: w!("DisvoiceT202"), hbrBackground: CreateSolidBrush(COLORREF(0)), ..Default::default() };
                RegisterClassW(&class);
                // Owned by the client: always above it, hidden with it.
                Some(CreateWindowExW(WS_EX_TOOLWINDOW, w!("DisvoiceT202"), w!("Disvoice"), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 10, 10, Some(client), None, Some(module.into()), None)?)
            }
        } else { None };
        let inner = Rc::new(Inner {
            client, popup, tx: tx.clone(), place: Cell::new((0, 0, 320, 200)), visible: Cell::new(true), closed: Cell::new(false),
            env: RefCell::default(), controller: RefCell::default(), web: RefCell::default(), pids: RefCell::default(),
        });
        FOLLOW.with_borrow_mut(|f| f.insert(client.0 as isize, inner.clone()));
        unsafe { let _ = SetWindowSubclass(client, Some(watch), 202, 0); }
        // One folder for the whole program: its windows share the browser.
        let folder = std::env::temp_dir().join(format!("disvoice-t202-{}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        let options = CoreWebView2EnvironmentOptions::default();
        unsafe { options.set_additional_browser_arguments("--autoplay-policy=no-user-gesture-required".into()); }
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let (i, page) = (inner.clone(), PAGE.replace("send({ k: \"loaded\" });", &format!("send({{ k: \"loaded\" }}); boot({});", o.boot())));
        let made = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |code, env| {
            code?;
            let Some(env) = env else { return Ok(()) };
            if i.closed.get() { return Ok(()); }
            *i.env.borrow_mut() = Some(env.clone());
            let parent = i.popup.unwrap_or(i.client);
            let env10: ICoreWebView2Environment10 = env.cast()?;
            let conf = unsafe { env10.CreateCoreWebView2ControllerOptions()? };
            unsafe { conf.SetIsInPrivateModeEnabled(true)?; }
            let (j, e) = (i.clone(), env.clone());
            let ready = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |code, controller| {
                if let Err(e) = &code { note(&j.tx, format!("controller failed {e}")); }
                code?;
                let Some(controller) = controller else { return Ok(()) };
                if j.closed.get() { unsafe { let _ = controller.Close(); } return Ok(()); }
                if let Err(e) = set_up(&j, &e, &controller, &page) { note(&j.tx, format!("set up failed {e:#}")); }
                Ok(())
            }));
            unsafe { env10.CreateCoreWebView2ControllerWithOptions(parent, &conf, &ready) }
        }));
        unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &HSTRING::from(folder.as_os_str()), &options, &made)?; }
        note(&tx, format!("mode {} composition_disabled={}", if o.owned { "owned window" } else { "child" }, std::env::var("GPUI_DISABLE_DIRECT_COMPOSITION").unwrap_or_default()));
        Ok(Self { inner, folder })
    }

    pub fn set_frame(&self, x: f64, y: f64, w: f64, h: f64, scale: f64) {
        let p = |v: f64| (v * scale).round() as i32;
        self.inner.place.set((p(x), p(y), p(x + w) - p(x), p(y + h) - p(y)));
        self.inner.put();
    }
    pub fn eval(&self, js: &str) {
        if let Some(w) = &*self.inner.web.borrow() { unsafe { let _ = w.ExecuteScript(&HSTRING::from(js), None); } }
    }
    pub fn set_visible(&self, on: bool) { self.inner.visible.set(on); self.inner.show(); }
    pub fn front(&self) {}
    pub fn restore(&self) { unsafe { let _ = ShowWindow(self.inner.client, SW_RESTORE); } }
    pub fn focus_player(&self) { if let Some(c) = &*self.inner.controller.borrow() { unsafe { let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC); } } }
    pub fn focus_client(&self) { unsafe { let _ = SetFocus(Some(self.inner.client)); } }

    /// Real place of the client's area on the screen.
    pub fn client_area(&self) -> (i32, i32) {
        let mut r = RECT::default();
        unsafe { let _ = GetClientRect(self.inner.client, &mut r); }
        (r.right, r.bottom)
    }

    /// Colours of our own page read on the screen, just inside its corners
    /// and its middle, then of the red border around it.
    pub fn pixels(&self) -> (usize, usize) {
        let (x, y, w, h) = self.inner.place.get();
        let mut at = POINT { x, y };
        unsafe {
            let _ = ClientToScreen(self.inner.client, &mut at);
            let dc = GetDC(None);
            let near = |c: COLORREF, r: i32, g: i32, b: i32| { let c = c.0 as i32; ((c & 255) - r).abs() + ((c >> 8 & 255) - g).abs() + ((c >> 16 & 255) - b).abs() < 60 };
            let inside = [(6, 6), (w - 7, 6), (6, h - 7), (w - 7, h - 7), (w / 2, h / 2)].iter().filter(|(a, b)| near(GetPixel(dc, at.x + a, at.y + b), 0, 200, 80)).count();
            let around = [(w / 2, -3), (-3, h / 2), (w + 2, h / 2), (w / 2, h + 2)].iter().filter(|(a, b)| near(GetPixel(dc, at.x + a, at.y + b), 255, 64, 64)).count();
            ReleaseDC(None, dc);
            (inside, around)
        }
    }

    pub fn facts(&self) -> String {
        let i = &self.inner;
        unsafe {
            let f = GetFocus();
            let mut scale = 0.;
            if let Some(c) = i.controller.borrow().as_ref().and_then(|c| c.cast::<ICoreWebView2Controller3>().ok()) { let _ = c.RasterizationScale(&mut scale); }
            format!("place={:?} dpi={} page_scale={scale} focus={} popup={}", i.place.get(), GetDpiForWindow(i.client), if f == i.client { "client" } else { "elsewhere" }, i.popup.is_some())
        }
    }
    pub fn processes(&self) -> Vec<(String, i32)> {
        let Some(env) = self.inner.env.borrow().as_ref().and_then(|e| e.cast::<ICoreWebView2Environment8>().ok()) else { return vec![] };
        let mut out = vec![];
        unsafe {
            let Ok(list) = env.GetProcessInfos() else { return out };
            let mut n = 0;
            let _ = list.Count(&mut n);
            for k in 0..n {
                if let Ok(p) = list.GetValueAtIndex(k) {
                    let (mut pid, mut kind) = (0, COREWEBVIEW2_PROCESS_KIND::default());
                    let _ = p.ProcessId(&mut pid);
                    let _ = p.Kind(&mut kind);
                    out.push((format!("k{}", kind.0), pid));
                }
            }
        }
        if !out.is_empty() { *self.inner.pids.borrow_mut() = out.clone(); }
        out
    }
    pub fn close(self) {
        let i = &self.inner;
        i.closed.set(true);
        unsafe {
            if let Some(c) = i.controller.borrow_mut().take() { let _ = c.Close(); }
            i.web.borrow_mut().take();
            i.env.borrow_mut().take();
            let _ = RemoveWindowSubclass(i.client, Some(watch), 202);
            if let Some(p) = i.popup { let _ = DestroyWindow(p); }
        }
        FOLLOW.with_borrow_mut(|f| f.remove(&(i.client.0 as isize)));
    }
    pub fn folder(&self) -> PathBuf { self.folder.clone() }
}

unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe { DefWindowProcW(h, m, w, l) } }

fn set_up(i: &Rc<Inner>, env: &ICoreWebView2Environment, controller: &ICoreWebView2Controller, page: &str) -> Result<()> {
    let mut token = 0i64;
    unsafe {
        let web = controller.CoreWebView2()?;
        let set = web.Settings()?;
        set.SetAreDevToolsEnabled(false)?;
        set.SetAreDefaultContextMenusEnabled(true)?;
        set.SetIsStatusBarEnabled(false)?;
        set.SetAreHostObjectsAllowed(false)?;
        let tx = i.tx.clone();
        web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let from = args_to_string(|s| args.Source(s));
                if from.starts_with(ORIGIN) { let _ = tx.try_send(args_to_string(|s| args.TryGetWebMessageAsString(s))); }
            }
            Ok(())
        })), &mut token)?;
        // Our page, answered from memory: nothing asks the network for it.
        web.AddWebResourceRequestedFilter(&HSTRING::from(format!("{ORIGIN}/*")), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        let (e, body) = (env.clone(), page.to_string());
        web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let stream = SHCreateMemStream(Some(body.as_bytes()));
                let answer = e.CreateWebResourceResponse(stream.as_ref(), 200, w!("OK"), w!("Content-Type: text/html; charset=utf-8\r\nReferrer-Policy: strict-origin-when-cross-origin"))?;
                args.SetResponse(&answer)?;
            }
            Ok(())
        })), &mut token)?;
        let tx = i.tx.clone();
        web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let uri = args_to_string(|s| args.Uri(s));
                let ok = uri.starts_with(ORIGIN);
                note(&tx, format!("navigation main allowed={ok} {uri}"));
                if !ok { args.SetCancel(true)?; }
            }
            Ok(())
        })), &mut token)?;
        let tx = i.tx.clone();
        web.add_FrameNavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let uri = args_to_string(|s| args.Uri(s));
                let ok = uri.starts_with("https://www.youtube.com/") || uri == "about:blank";
                note(&tx, format!("navigation frame allowed={ok} {}", uri.chars().take(110).collect::<String>()));
                if !ok { args.SetCancel(true)?; }
            }
            Ok(())
        })), &mut token)?;
        let tx = i.tx.clone();
        web.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args { note(&tx, format!("popup asked {}", args_to_string(|s| args.Uri(s)))); args.SetHandled(true)?; }
            Ok(())
        })), &mut token)?;
        let tx = i.tx.clone();
        web.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                let _ = args.PermissionKind(&mut kind);
                note(&tx, format!("permission {} refused", kind.0));
                args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
            }
            Ok(())
        })), &mut token)?;
        let tx = i.tx.clone();
        web.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, _| { note(&tx, "a process of WebView2 failed".into()); Ok(()) })), &mut token)?;
        let tx = i.tx.clone();
        controller.add_AcceleratorKeyPressed(&AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let (mut key, mut kind) = (0, COREWEBVIEW2_KEY_EVENT_KIND::default());
                args.VirtualKey(&mut key)?;
                args.KeyEventKind(&mut kind)?;
                // Escape only: nothing else typed is written down.
                if key == 27 && kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN { let _ = tx.try_send(r#"{"k":"escape","from":"player"}"#.into()); }
            }
            Ok(())
        })), &mut token)?;
        for got in [true, false] {
            let tx = i.tx.clone();
            let h = FocusChangedEventHandler::create(Box::new(move |_, _| { note(&tx, format!("player focus {got}")); Ok(()) }));
            if got { controller.add_GotFocus(&h, &mut token)? } else { controller.add_LostFocus(&h, &mut token)? }
        }
        *i.web.borrow_mut() = Some(web.clone());
        *i.controller.borrow_mut() = Some(controller.clone());
        i.put();
        i.show();
        web.Navigate(&HSTRING::from(format!("{ORIGIN}/")))?;
    }
    Ok(())
}

/// Private memory in MB and processor seconds of a process; `None` once gone.
pub fn usage(pid: i32) -> Option<(f64, f64)> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid as u32).ok()?;
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        let mut code = 0;
        let _ = GetExitCodeProcess(h, &mut code);
        let ok = GetProcessMemoryInfo(h, (&raw mut m).cast(), size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32).is_ok();
        let (mut a, mut b, mut k, mut u) = Default::default();
        let _ = GetProcessTimes(h, &mut a, &mut b, &mut k, &mut u);
        let _ = CloseHandle(h);
        let s = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7;
        (ok && code == 259).then(|| (m.PrivateUsage as f64 / 1048576., s(k) + s(u)))
    }
}

/// Screens: place, size and scale.
pub fn screens() -> Vec<(RECT, u32)> {
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, r: *mut RECT, out: LPARAM) -> windows::core::BOOL {
        let (mut x, mut y) = (96, 96);
        unsafe {
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            (*(out.0 as *mut Vec<(RECT, u32)>)).push((*r, x));
        }
        true.into()
    }
    let mut out: Vec<(RECT, u32)> = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut out as isize)); }
    out
}

/// The client's window, to move it outside of any borrow of gpui: a resize
/// asked while gpui holds its window is not seen by it.
pub fn window_of(p: &Player) -> isize { p.inner.client.0 as isize }

/// Moves the client's window, physical pixels.
pub fn move_window(hwnd: isize, x: i32, y: i32, w: i32, h: i32) {
    unsafe { let _ = SetWindowPos(HWND(hwnd as *mut _), Some(HWND_TOP), x, y, w, h, SWP_NOACTIVATE); }
}

/// F8 wherever the keyboard is, as the push-to-talk key: raw input given to
/// a hidden window (`RIDEV_INPUTSINK`). No other key is looked at.
pub fn raw_keys(tx: Sender<String>) {
    use windows::Win32::UI::Input::*;
    std::thread::spawn(move || unsafe {
        let Ok(hwnd) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) else { return };
        let device = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
        if let Err(e) = RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) { note(&tx, format!("raw input refused {e}")); return; }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == WM_INPUT {
                let mut raw = RAWINPUT::default();
                let mut n = size_of::<RAWINPUT>() as u32;
                GetRawInputData(HRAWINPUT(m.lParam.0 as *mut _), RID_INPUT, Some((&raw mut raw).cast()), &mut n, size_of::<RAWINPUTHEADER>() as u32);
                if raw.data.keyboard.VKey == 0x77 {
                    let up = raw.data.keyboard.Flags & 1 == 1;
                    let _ = tx.try_send(serde_json::json!({"k": "raw-key", "m": if up { "F8 up" } else { "F8 down" }}).to_string());
                }
            }
            DispatchMessageW(&m);
        }
    });
}
