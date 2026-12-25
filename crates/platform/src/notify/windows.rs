//! Toasts (T118): `ToastNotificationManager::CreateToastNotifierWithId`
//! under [`APP_ID`], registered for the user under
//! `HKCU\Software\Classes\AppUserModelId\<id>` (`DisplayName`), the
//! process taking that identifier before its first window. WinRT on a
//! thread of its own, in the multithreaded apartment (GPUI's main thread
//! is single-threaded): the engine's orders reach it by a channel, and
//! nothing waits on it but the end, at most [`CLOSE_WAIT`].
//!
//! No COM activator is registered: a click reaches `Activated`, on a
//! thread of WinRT, while the process runs (window hidden included), and
//! does nothing once it has ended. Windows asks nothing: the user turns
//! notifications off in its settings, read as the authorization. At the
//! end, the toasts left in the Action Center are cleared.

use std::collections::VecDeque;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use disvoice_client_core::desktop::{
    Authorization, Notifier, NotifierEvent, NotifierEvents, SystemNotification,
};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    NotificationSetting, ToastActivatedEventArgs, ToastNotification, ToastNotificationManager,
    ToastNotifier,
};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::core::{HSTRING, IInspectable, Interface, w};

use super::{APP_ID, open_settings_page, toast_label, toast_xml};

/// Longest wait for the toasts' thread when it closes.
const CLOSE_WAIT: Duration = Duration::from_millis(500);

/// Toasts kept alive by the thread: a click on one dropped could no
/// longer reach its `Activated` handler; the oldest go first.
const KEPT: usize = 32;

/// An order of the engine.
enum Order {
    Authorize,
    Show(SystemNotification),
}

/// The engine's handle on the toasts' thread.
pub(super) struct Toasts {
    /// `None` once closing.
    orders: Option<mpsc::Sender<Order>>,
    /// Disconnected when the thread ends.
    done: mpsc::Receiver<()>,
}

impl Toasts {
    /// Registers the identifier, gives it to the process, and starts the
    /// thread without waiting for it.
    pub(super) fn open(events: NotifierEvents) -> Self {
        register_app_id();
        let app_id = HSTRING::from(APP_ID);
        // SAFETY: a valid identifier, before the first window.
        if let Err(error) = unsafe { SetCurrentProcessExplicitAppUserModelID(&app_id) } {
            tracing::warn!("application identifier not set: {error}");
        }
        let (orders, received) = mpsc::channel();
        let (finished, done) = mpsc::channel::<()>();
        let events = Arc::new(events);
        let started = std::thread::Builder::new()
            .name("disvoice-toasts".into())
            .spawn(move || {
                // Dropped when the thread ends, whatever happens.
                let _finished = finished;
                run(&events, &received);
            });
        if let Err(error) = started {
            tracing::warn!("toasts not started: {error}");
        }
        Self {
            orders: Some(orders),
            done,
        }
    }

    fn send(&self, order: Order) {
        if let Some(orders) = &self.orders {
            let _ = orders.send(order);
        }
    }
}

impl Notifier for Toasts {
    /// Windows asks nothing: the setting of the system is read.
    fn authorize(&mut self, _ask: bool) {
        self.send(Order::Authorize);
    }

    fn show(&mut self, notification: &SystemNotification) {
        self.send(Order::Show(notification.clone()));
    }

    fn open_settings(&mut self) {
        open_settings_page();
    }
}

impl Drop for Toasts {
    /// The thread clears the Action Center and ends; waited for at most
    /// [`CLOSE_WAIT`].
    fn drop(&mut self) {
        self.orders = None;
        let _ = self.done.recv_timeout(CLOSE_WAIT);
    }
}

/// `DisplayName` of the identifier: the name the toasts show.
fn register_app_id() {
    let name: Vec<u16> = "Disvoice".encode_utf16().chain(Some(0)).collect();
    let key = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{APP_ID}"));
    // SAFETY: `name` is a null-terminated UTF-16 string whose byte length
    // is given; `key` lives until the call returns; the key is created if
    // missing.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &key,
            w!("DisplayName"),
            REG_SZ.0,
            Some(name.as_ptr().cast()),
            (name.len() * 2) as u32,
        )
    };
    if status != ERROR_SUCCESS {
        tracing::warn!("application identifier not registered: {status:?}");
    }
}

/// The toasts' thread: the orders, until the handle is dropped.
fn run(events: &Arc<NotifierEvents>, orders: &mpsc::Receiver<Order>) {
    if let Err(error) = crate::com::keep_multithreaded() {
        tracing::warn!("COM not kept for the toasts: {error}");
    }
    // SAFETY: once, on this thread, before any WinRT call; balanced by
    // `CoUninitialize` below when it succeeded.
    let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    serve(events, orders);
    if initialized {
        // SAFETY: the matching call, on the same thread, once every WinRT
        // object of `serve` is dropped.
        unsafe { CoUninitialize() };
    }
}

/// The orders, until the handle is dropped; then the Action Center is
/// cleared.
fn serve(events: &Arc<NotifierEvents>, orders: &mpsc::Receiver<Order>) {
    let app_id = HSTRING::from(APP_ID);
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&app_id);
    let mut kept = VecDeque::with_capacity(KEPT);
    let mut shown: u64 = 0;
    while let Ok(order) = orders.recv() {
        match (order, &notifier) {
            (Order::Authorize, Ok(notifier)) => {
                events(NotifierEvent::Authorization(authorization(notifier)));
            }
            (Order::Authorize, Err(_)) => {
                events(NotifierEvent::Authorization(Authorization::Unavailable));
            }
            (Order::Show(notification), Ok(notifier)) => {
                shown += 1;
                match show(notifier, &notification, shown, events) {
                    Ok(toast) => {
                        if kept.len() == KEPT {
                            kept.pop_front();
                        }
                        kept.push_back(toast);
                    }
                    Err(error) => tracing::warn!("toast not shown: {error}"),
                }
            }
            (Order::Show(_), Err(_)) => {}
        }
    }
    if let Ok(history) = ToastNotificationManager::History() {
        let _ = history.ClearWithId(&app_id);
    }
}

/// The user's setting for the client's toasts.
fn authorization(notifier: &ToastNotifier) -> Authorization {
    match notifier.Setting() {
        Ok(NotificationSetting::Enabled) => Authorization::Granted,
        Ok(_) => Authorization::Denied,
        Err(_) => Authorization::Unavailable,
    }
}

/// Shows one silent toast, given back to be kept; its click gives back
/// its key.
fn show(
    notifier: &ToastNotifier,
    notification: &SystemNotification,
    tag: u64,
    events: &Arc<NotifierEvents>,
) -> windows::core::Result<ToastNotification> {
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(toast_xml(notification)))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    // Grouped by place in the Action Center; each its own tag, so none
    // replaces another.
    toast.SetGroup(&HSTRING::from(toast_label(&notification.group)))?;
    toast.SetTag(&HSTRING::from(tag.to_string()))?;
    let clicked = Arc::clone(events);
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, args| {
            let key = args
                .as_ref()
                .and_then(|args| args.cast::<ToastActivatedEventArgs>().ok())
                .and_then(|args| args.Arguments().ok());
            if let Some(key) = key {
                clicked(NotifierEvent::Clicked(key.to_string()));
            }
            Ok(())
        },
    ))?;
    notifier.Show(&toast)?;
    Ok(toast)
}
