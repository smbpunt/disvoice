//! `UNUserNotificationCenter` (T118). Outside an application bundle,
//! `currentNotificationCenter` raises an Objective-C exception that ends
//! the process: the bundle identifier is checked first, and without one
//! the notifications are unavailable. A client launched from a terminal
//! without being registered gets `UNErrorDomain 1` when it asks: taken as
//! a refusal.
//!
//! The centre is used on the main thread only, through the main queue,
//! like the icon. Its completion handlers and its delegate run on a queue
//! of the framework: they only pass the event on. The delegate is set at
//! launch, before the first click can come, and kept alive with the
//! centre (it is held weakly). No sound: `sound` stays nil (F347).

use std::ptr::NonNull;
use std::sync::Arc;

use block2::RcBlock;
use dispatch2::{DispatchQueue, MainThreadBound};
use disvoice_client_core::desktop::{
    Authorization, Notifier, NotifierEvent, NotifierEvents, SystemNotification,
};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, MainThreadMarker, define_class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSettings, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

use super::{key_of_request, open_settings_page, request_id};

/// What the delegate keeps: where the clicks go.
struct Ivars {
    events: Arc<NotifierEvents>,
}

define_class!(
    // SAFETY: `NSObject` has no subclassing requirement; the class does not
    // implement `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "DisvoiceNotificationDelegate"]
    #[ivars = Ivars]
    struct Delegate;

    // SAFETY: `NSObjectProtocol` has no safety requirement.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the methods below have the signatures of the protocol.
    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        /// The window in front: banner and list, without sound (F347).
        // SAFETY: the protocol's signature; the handler is called once.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            completion_handler: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            completion_handler
                .call((UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List,));
        }

        /// A click (F346): its key goes to the client; the handler is
        /// always called.
        // SAFETY: the protocol's signature; the handler is called once.
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            completion_handler: &block2::DynBlock<dyn Fn()>,
        ) {
            let identifier = response.notification().request().identifier().to_string();
            if let Some(key) = key_of_request(&identifier) {
                (self.ivars().events)(NotifierEvent::Clicked(key.to_owned()));
            }
            completion_handler.call(());
        }
    }
);

impl Delegate {
    fn new(events: Arc<NotifierEvents>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars { events });
        // SAFETY: `init` of `NSObject`, on an allocated instance whose
        // ivars are set.
        unsafe { msg_send![super(this), init] }
    }
}

/// The centre and its delegate, on the main thread.
struct Center {
    center: Retained<UNUserNotificationCenter>,
    _delegate: Retained<Delegate>,
}

impl Drop for Center {
    fn drop(&mut self) {
        self.center.setDelegate(None);
    }
}

/// The engine's handle on the notifications.
pub(super) struct MacNotifier {
    center: Option<Arc<MainThreadBound<Center>>>,
    events: Arc<NotifierEvents>,
    /// This launch, in the identifiers: a notification left by an earlier
    /// launch is never replaced.
    launch: u64,
    /// Number of the next notification: each request has its own
    /// identifier, or the system would replace the previous one.
    next: u64,
}

impl MacNotifier {
    /// The centre with its delegate, on the main thread; `None` elsewhere
    /// or outside an application bundle.
    pub(super) fn open(events: NotifierEvents) -> Result<Self, NotifierEvents> {
        let Some(mtm) = MainThreadMarker::new() else {
            return Err(events);
        };
        if NSBundle::mainBundle().bundleIdentifier().is_none() {
            return Err(events);
        }
        let events = Arc::new(events);
        let center = UNUserNotificationCenter::currentNotificationCenter();
        let delegate = Delegate::new(Arc::clone(&events));
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        let center = Center {
            center,
            _delegate: delegate,
        };
        Ok(Self {
            center: Some(Arc::new(MainThreadBound::new(center, mtm))),
            events,
            launch: launch_stamp(),
            next: 0,
        })
    }

    /// Runs `order` on the main queue, with the centre.
    fn on_main(&self, order: impl FnOnce(&Center) + Send + 'static) {
        let Some(center) = self.center.clone() else {
            return;
        };
        DispatchQueue::main().exec_async(move || {
            if let Some(mtm) = MainThreadMarker::new() {
                order(center.get(mtm));
            }
        });
    }
}

/// The authorization of a status read in the settings.
fn authorization(status: UNAuthorizationStatus) -> Authorization {
    if status == UNAuthorizationStatus::NotDetermined {
        Authorization::Undetermined
    } else if status == UNAuthorizationStatus::Authorized
        || status == UNAuthorizationStatus::Provisional
        || status == UNAuthorizationStatus::Ephemeral
    {
        Authorization::Granted
    } else {
        Authorization::Denied
    }
}

/// Asks for alerts, without sound nor badge; the answer, or an error
/// (`UNErrorDomain 1` outside a registered application), is a grant or a
/// refusal.
fn ask(center: &UNUserNotificationCenter, events: Arc<NotifierEvents>) {
    let handler = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
        let answer = if granted.as_bool() {
            Authorization::Granted
        } else {
            Authorization::Denied
        };
        events(NotifierEvent::Authorization(answer));
    });
    center
        .requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &handler);
}

impl Notifier for MacNotifier {
    /// Reads the settings; never asked and `ask`, asks on the main queue,
    /// then tells the answer.
    fn authorize(&mut self, ask_first: bool) {
        let Some(shared) = self.center.clone() else {
            return;
        };
        let events = Arc::clone(&self.events);
        self.on_main(move |center| {
            let handler = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
                // SAFETY: the framework passes a valid settings object that
                // lives during the call.
                let status = unsafe { settings.as_ref() }.authorizationStatus();
                let read = authorization(status);
                if read != Authorization::Undetermined || !ask_first {
                    events(NotifierEvent::Authorization(read));
                    return;
                }
                let (shared, events) = (Arc::clone(&shared), Arc::clone(&events));
                DispatchQueue::main().exec_async(move || {
                    if let Some(mtm) = MainThreadMarker::new() {
                        ask(&shared.get(mtm).center, events);
                    }
                });
            });
            center
                .center
                .getNotificationSettingsWithCompletionHandler(&handler);
        });
    }

    fn show(&mut self, notification: &SystemNotification) {
        let identifier = request_id(self.launch, self.next, &notification.key);
        self.next += 1;
        let notification = notification.clone();
        self.on_main(move |center| {
            let content = UNMutableNotificationContent::new();
            content.setTitle(&NSString::from_str(&notification.title));
            content.setSubtitle(&NSString::from_str(&notification.subtitle));
            content.setBody(&NSString::from_str(&notification.body));
            content.setThreadIdentifier(&NSString::from_str(&notification.group));
            let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
                &NSString::from_str(&identifier),
                &content,
                None,
            );
            center
                .center
                .addNotificationRequest_withCompletionHandler(&request, None);
        });
    }

    fn open_settings(&mut self) {
        open_settings_page();
    }
}

impl Drop for MacNotifier {
    /// The centre is let go of on the main queue, never from another
    /// thread.
    fn drop(&mut self) {
        if let Some(center) = self.center.take() {
            DispatchQueue::main().exec_async(move || drop(center));
        }
    }
}

/// Milliseconds since 1970 at the launch: differs from one launch to the
/// next.
fn launch_stamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}
