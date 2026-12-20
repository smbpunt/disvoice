//! The system's notifications (F341, F345 to F348), shown silent, their
//! click given back with the key of the notification. What they say and
//! when they show is decided by `disvoice-client-core`.
//!
//! - macOS: `UNUserNotificationCenter` (`macos`), its authorization asked
//!   once, then only read again.
//! - Windows: a toast (`windows`), under the application identifier
//!   [`APP_ID`] registered for the user; or, as the fallback chosen by
//!   [`DELIVERY`], a balloon of the icon near the clock. No request: the
//!   user turns them off in the system's settings.
//! - Other systems: unavailable.
//!
//! The words given to the system (identifier of a request, toast XML,
//! fixed fields of a balloon) are built by pure functions, tested on every
//! system.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(windows))]
mod unavailable;
#[cfg(windows)]
mod windows;

use disvoice_client_core::desktop::{Notifier, NotifierEvents};

use crate::tray::TrayLink;

/// How notifications reach the user under Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// A toast of the system, in the Action Center.
    Toast,
    /// A balloon of the icon near the clock.
    Balloon,
}

/// Under Windows, a toast; the balloon is the fallback, if the hand
/// trials show the toast does not come or does not bring the window back
/// (T130.2).
pub const DELIVERY: Delivery = Delivery::Toast;

/// Application identifier of the client under Windows (toasts, taskbar).
pub const APP_ID: &str = "Disvoice.Client";

/// Page of the system's notification settings (F348).
#[cfg(target_os = "macos")]
const SETTINGS_PAGE: (&str, &str) = (
    "open",
    "x-apple.systempreferences:com.apple.preference.notifications",
);
#[cfg(windows)]
const SETTINGS_PAGE: (&str, &str) = ("explorer.exe", "ms-settings:notifications");

/// The notifications of this system; their events go to `events`, on the
/// system's thread. To call on the main thread, before the main window
/// opens: on macOS the centre's delegate is set there, on Windows the
/// process takes its application identifier.
pub fn open(events: NotifierEvents, tray: &TrayLink) -> Box<dyn Notifier> {
    #[cfg(target_os = "macos")]
    {
        let _ = tray;
        match macos::MacNotifier::open(events) {
            Ok(notifier) => Box::new(notifier),
            Err(events) => Box::new(unavailable::Unavailable { events }),
        }
    }
    #[cfg(windows)]
    {
        match DELIVERY {
            Delivery::Toast => Box::new(windows::Toasts::open(events)),
            Delivery::Balloon => Box::new(tray.balloons(events)),
        }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = tray;
        Box::new(unavailable::Unavailable { events })
    }
}

/// Opens the page of the system's notification settings (F348), on a
/// thread of its own: the command is waited for there, never by the
/// caller.
#[cfg(any(target_os = "macos", windows))]
pub(crate) fn open_settings_page() {
    let (program, page) = SETTINGS_PAGE;
    let started = std::thread::Builder::new()
        .name("disvoice-settings".into())
        .spawn(move || std::process::Command::new(program).arg(page).status());
    if let Err(error) = started {
        tracing::warn!("system settings not opened: {error}");
    }
}

/// Separates the number of a request from its key.
#[cfg(any(target_os = "macos", test))]
const REQUEST_SEPARATOR: char = '|';

/// Identifier of the `number`th request of the launch `launch`: each its
/// own, or the system would replace the previous one, including one left
/// by an earlier launch; the key follows.
#[cfg(any(target_os = "macos", test))]
fn request_id(launch: u64, number: u64, key: &str) -> String {
    format!("{launch}.{number}{REQUEST_SEPARATOR}{key}")
}

/// The key of a request identifier; `None` for one that is not ours.
#[cfg(any(target_os = "macos", test))]
fn key_of_request(identifier: &str) -> Option<&str> {
    let (numbers, key) = identifier.split_once(REQUEST_SEPARATOR)?;
    let (launch, number) = numbers.split_once('.')?;
    launch.parse::<u64>().ok()?;
    number.parse::<u64>().ok().map(|_| key)
}

/// The XML of a silent toast (F347) whose click gives back its key.
#[cfg(any(windows, test))]
fn toast_xml(notification: &disvoice_client_core::desktop::SystemNotification) -> String {
    format!(
        "<toast launch=\"{}\"><visual><binding template=\"ToastGeneric\">\
         <text>{}</text><text>{}</text><text>{}</text>\
         </binding></visual><audio silent=\"true\"/></toast>",
        escape(&notification.key),
        escape(&notification.title),
        escape(&notification.subtitle),
        escape(&notification.body),
    )
}

/// Text made safe for an XML attribute or element: the control
/// characters XML refuses are left out (`LoadXml` would refuse the whole
/// toast), the markup characters escaped.
#[cfg(any(windows, test))]
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\t' | '\n' | '\r' => escaped.push(character),
            control if control.is_control() => {}
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// The longest group of a toast Windows takes, in UTF-16 units.
#[cfg(any(windows, test))]
const TOAST_LABEL_MAX: usize = 64;

/// `text` cut to what Windows takes as the group of a toast, never in
/// the middle of a pair.
#[cfg(any(windows, test))]
fn toast_label(text: &str) -> String {
    let mut used = 0;
    text.chars()
        .take_while(|character| {
            used += character.len_utf16();
            used <= TOAST_LABEL_MAX
        })
        .collect()
}

/// Copies `text` into a fixed, null-terminated UTF-16 field of the
/// system, cut if too long (never in the middle of a pair).
#[cfg(any(windows, test))]
pub(crate) fn copy_utf16(field: &mut [u16], text: &str) {
    field.fill(0);
    let room = field.len().saturating_sub(1);
    let mut used = 0;
    for character in text.chars() {
        let mut units = [0u16; 2];
        let units = character.encode_utf16(&mut units);
        if used + units.len() > room {
            break;
        }
        field[used..used + units.len()].copy_from_slice(units);
        used += units.len();
    }
}

#[cfg(test)]
mod tests {
    use disvoice_client_core::desktop::SystemNotification;

    use super::*;

    /// F346: the key comes back from the identifier of its request, which
    /// differs from one notification and one launch to the next; a
    /// foreign one gives nothing.
    #[test]
    fn a_request_gives_back_its_key() {
        let key = "7 voice.example:7443";
        assert_ne!(request_id(5, 1, key), request_id(5, 2, key));
        assert_ne!(
            request_id(5, 1, key),
            request_id(6, 1, key),
            "another launch"
        );
        assert_eq!(key_of_request(&request_id(5, 3, key)), Some(key));
        assert_eq!(key_of_request("other"), None);
        assert_eq!(key_of_request("x|7 a"), None);
        assert_eq!(key_of_request("1.x|7 a"), None);
    }

    /// F347: the toast is silent; its texts and key are escaped, the key
    /// given back as its launch argument.
    #[test]
    fn the_toast_is_silent_and_escaped() {
        let xml = toast_xml(&SystemNotification {
            key: "7 [::1]:7443".into(),
            title: "Tom & \"Jerry\"".into(),
            subtitle: "Club · #général".into(),
            body: "<b>salut</b>".into(),
            group: "g".into(),
        });
        assert!(xml.contains("<audio silent=\"true\"/>"));
        assert!(xml.contains("launch=\"7 [::1]:7443\""));
        assert!(xml.contains("<text>Tom &amp; &quot;Jerry&quot;</text>"));
        assert!(xml.contains("<text>&lt;b&gt;salut&lt;/b&gt;</text>"));
        assert!(xml.contains("Club · #général"));
    }

    /// M9: the control characters XML refuses are left out; tab and line
    /// breaks stay.
    #[test]
    fn control_characters_leave_the_toast() {
        assert_eq!(escape("a\u{0}b\u{1b}c\u{7f}"), "abc");
        assert_eq!(escape("a\tb\nc"), "a\tb\nc");
    }

    /// M9: the group of a toast is cut to 64 UTF-16 units.
    #[test]
    fn the_toast_group_is_cut() {
        assert_eq!(toast_label("short"), "short");
        let long = "a".repeat(100);
        assert_eq!(toast_label(&long).len(), 64);
        let pairs = "😀".repeat(40);
        assert_eq!(toast_label(&pairs).chars().count(), 32);
    }

    /// A balloon field holds what fits, null-terminated, and never half a
    /// pair.
    #[test]
    fn a_fixed_field_is_cut_and_terminated() {
        let mut field = [7u16; 4];
        copy_utf16(&mut field, "abcdef");
        assert_eq!(field, [97, 98, 99, 0]);
        let mut field = [7u16; 4];
        copy_utf16(&mut field, "ab😀");
        assert_eq!(field, [97, 98, 0, 0]);
        let mut field = [7u16; 4];
        copy_utf16(&mut field, "");
        assert_eq!(field, [0; 4]);
    }
}
