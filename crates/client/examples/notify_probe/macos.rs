//! macOS side: `UNUserNotificationCenter`. Needs a bundle: outside one,
//! `currentNotificationCenter` raises an Objective-C exception, so the
//! bundle identifier is checked first.
//!
//! The completion handlers run on a queue of the framework, not on the
//! main thread: they only send their result through a channel, and the
//! main thread waits for it while running its run loop (the delegate is
//! called from there or from that queue; it prints which).

use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, MainThreadMarker, define_class, msg_send};
use objc2_foundation::{NSArray, NSBundle, NSDate, NSError, NSRunLoop, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSetting, UNNotificationSettings, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};

use crate::{COUNT, Options, WAIT, summary};

/// Prefix of every request identifier of the probe.
const PREFIX: &str = "notify_probe.";

define_class!(
    /// Delegate of the notification center: prints a click on a
    /// notification, and lets a notification show while the app is in front.
    #[unsafe(super(NSObject))]
    #[name = "DisvoiceNotifyProbeDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            notification: &UNNotification,
            completion_handler: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            println!(
                "delegate: will present {} (main thread: {})",
                notification.request().identifier(),
                MainThreadMarker::new().is_some()
            );
            // Banner and list, no sound: the client plays its own cue.
            completion_handler
                .call((UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            completion_handler: &block2::DynBlock<dyn Fn()>,
        ) {
            println!(
                "(d) delegate: opened {} action {} (main thread: {})",
                response.notification().request().identifier(),
                response.actionIdentifier(),
                MainThreadMarker::new().is_some()
            );
            completion_handler.call(());
        }
    }
);

impl Delegate {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(());
        // SAFETY: `NSObject`'s designated initializer, on a fresh object.
        unsafe { msg_send![super(this), init] }
    }
}

pub fn run(options: &Options) {
    let bundle = NSBundle::mainBundle().bundleIdentifier();
    println!("bundle: {:?}", bundle.as_ref().map(|id| id.to_string()));
    if bundle.is_none() {
        // Calling `currentNotificationCenter` here would raise
        // "bundleProxyForCurrentProcess is nil" and abort the process.
        println!("(c) outside a bundle: notifications unavailable");
        return;
    }
    let center = UNUserNotificationCenter::currentNotificationCenter();
    let delegate = Delegate::new();
    center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    println!("(a) state before: {}", read_state(&center));
    let granted = authorize(&center);
    println!("(a) state after: {}", read_state(&center));

    if granted == Some(true) {
        post_many(&center);
        if let Some(seconds) = options.click {
            wait_click(&center, seconds);
        }
    } else {
        println!("(b) not measured: authorization not granted");
    }
    clean(&center);
    center.setDelegate(None);
}

/// (a) Asks for alerts and the badge (one system dialog); `None` without
/// an answer within `WAIT`.
fn authorize(center: &UNUserNotificationCenter) -> Option<bool> {
    let (sender, receiver) = mpsc::channel();
    let start = Instant::now();
    let handler = RcBlock::new(move |granted: Bool, error: *mut NSError| {
        // SAFETY: the framework passes either null or a valid `NSError`
        // that lives during the call.
        let error = unsafe { error.as_ref() }.map(describe);
        let _ = sender.send((granted.as_bool(), error, start.elapsed()));
    });
    center.requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Badge,
        &handler,
    );
    match wait(&receiver, WAIT) {
        Some((granted, error, elapsed)) => {
            println!(
                "(a) answer: granted {granted}, error {}, after {:.1} ms",
                error.as_deref().unwrap_or("none"),
                elapsed.as_secs_f64() * 1000.0
            );
            Some(granted)
        }
        None => {
            println!("(a) no answer within {} s", WAIT.as_secs());
            None
        }
    }
}

/// Authorization state and alert style, read through the settings.
fn read_state(center: &UNUserNotificationCenter) -> String {
    let (sender, receiver) = mpsc::channel();
    let start = Instant::now();
    let handler = RcBlock::new(move |settings: std::ptr::NonNull<UNNotificationSettings>| {
        // SAFETY: the framework passes a valid settings object that lives
        // during the call.
        let settings = unsafe { settings.as_ref() };
        let _ = sender.send(format!(
            "{} (alerts {}, badge {}, sound {}, style {})",
            status(settings.authorizationStatus()),
            setting(settings.alertSetting()),
            setting(settings.badgeSetting()),
            setting(settings.soundSetting()),
            settings.alertStyle().0,
        ));
    });
    center.getNotificationSettingsWithCompletionHandler(&handler);
    match wait(&receiver, Duration::from_secs(5)) {
        Some(state) => format!(
            "{state}, read in {:.1} ms",
            start.elapsed().as_secs_f64() * 1000.0
        ),
        None => "no answer".to_owned(),
    }
}

/// (b) `COUNT` silent notifications, one after the other: time from the
/// request to the end of `add`.
fn post_many(center: &UNUserNotificationCenter) {
    let mut samples = Vec::with_capacity(COUNT);
    let mut errors = 0;
    for index in 0..COUNT {
        match post(center, index, "Message from the probe") {
            Some(Ok(elapsed)) => samples.push(elapsed),
            Some(Err(error)) => {
                errors += 1;
                println!("(b) add {index}: error {error}");
            }
            None => {
                errors += 1;
                println!("(b) add {index}: no answer");
            }
        }
    }
    println!(
        "(b) add: {}, {} ok, {errors} errors",
        summary(&samples),
        samples.len()
    );
    // Let the system file them, then count what it delivered.
    pump(Duration::from_millis(500));
    println!("(b) delivered: {}", delivered(center));
}

/// Posts one silent notification; the time of `add`, or its error.
fn post(
    center: &UNUserNotificationCenter,
    index: usize,
    body: &str,
) -> Option<Result<Duration, String>> {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str("Disvoice · notify_probe"));
    content.setSubtitle(&NSString::from_str("#general"));
    content.setBody(&NSString::from_str(&format!("{body} {}", index + 1)));
    content.setThreadIdentifier(&NSString::from_str("notify_probe"));
    // No sound: `sound` stays nil.
    let identifier = NSString::from_str(&format!("{PREFIX}{index}"));
    let request =
        UNNotificationRequest::requestWithIdentifier_content_trigger(&identifier, &content, None);
    let (sender, receiver) = mpsc::channel();
    let start = Instant::now();
    let handler = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: null or a valid `NSError` during the call.
        let error = unsafe { error.as_ref() }.map(describe);
        let _ = sender.send(match error {
            Some(error) => Err(error),
            None => Ok(start.elapsed()),
        });
    });
    center.addNotificationRequest_withCompletionHandler(&request, Some(&handler));
    wait(&receiver, WAIT)
}

/// (d) One notification, then the run loop for `seconds`: a click made by
/// hand reaches the delegate, which prints it.
fn wait_click(center: &UNUserNotificationCenter, seconds: u64) {
    match post(center, COUNT, "Click this notification") {
        Some(Ok(_)) => println!("(d) posted; waiting {seconds} s for a click"),
        other => println!("(d) post failed: {other:?}"),
    }
    pump(Duration::from_secs(seconds));
}

/// Number of delivered notifications of the probe still shown.
fn delivered(center: &UNUserNotificationCenter) -> String {
    let (sender, receiver) = mpsc::channel();
    let handler = RcBlock::new(
        move |notifications: std::ptr::NonNull<NSArray<UNNotification>>| {
            // SAFETY: a valid array during the call.
            let notifications = unsafe { notifications.as_ref() };
            let ours = notifications
                .iter()
                .filter(|item| item.request().identifier().to_string().starts_with(PREFIX))
                .count();
            let _ = sender.send(ours);
        },
    );
    center.getDeliveredNotificationsWithCompletionHandler(&handler);
    match wait(&receiver, Duration::from_secs(5)) {
        Some(count) => count.to_string(),
        None => "no answer".to_owned(),
    }
}

/// Removes every pending and delivered notification of the probe.
fn clean(center: &UNUserNotificationCenter) {
    center.removeAllPendingNotificationRequests();
    center.removeAllDeliveredNotifications();
    pump(Duration::from_millis(500));
    println!("end: delivered left {}", delivered(center));
}

/// Waits for one value while running the main run loop.
fn wait<T>(receiver: &Receiver<T>, timeout: Duration) -> Option<T> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Ok(value) = receiver.recv_timeout(Duration::from_millis(1)) {
            return Some(value);
        }
        pump(Duration::ZERO);
    }
    None
}

/// Runs the main run loop for `duration` (at least one pass).
fn pump(duration: Duration) {
    let run_loop = NSRunLoop::currentRunLoop();
    let deadline = Instant::now() + duration;
    loop {
        run_loop.runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.01));
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn describe(error: &NSError) -> String {
    format!(
        "{} {} ({})",
        error.domain(),
        error.code(),
        error.localizedDescription()
    )
}

fn status(status: UNAuthorizationStatus) -> &'static str {
    match status {
        UNAuthorizationStatus::NotDetermined => "notDetermined",
        UNAuthorizationStatus::Denied => "denied",
        UNAuthorizationStatus::Authorized => "authorized",
        UNAuthorizationStatus::Provisional => "provisional",
        UNAuthorizationStatus::Ephemeral => "ephemeral",
        _ => "unknown",
    }
}

fn setting(setting: UNNotificationSetting) -> &'static str {
    match setting {
        UNNotificationSetting::NotSupported => "notSupported",
        UNNotificationSetting::Disabled => "disabled",
        UNNotificationSetting::Enabled => "enabled",
        _ => "unknown",
    }
}
