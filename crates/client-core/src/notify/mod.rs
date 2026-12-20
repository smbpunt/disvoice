//! "Does this message warn me?" (F341 to F349, F354, F360): the
//! notification levels of servers and places and their inheritance
//! ([`Level`]), the one rule that decides a notification and a sound
//! ([`decide`]), whether a place counts in the badges and on the home
//! ([`counts`]), the settings kept in `notifications.json`, and the
//! target a click opens. All of it is pure and stays on the client: no
//! level is ever sent to a server. The system shows the notification
//! through [`crate::desktop::Notifier`].

mod decide;
mod level;
mod prefs;
mod target;

pub(crate) use decide::{Author, Calls, Incoming, Settings, Sight, decide};
pub use level::Level;
pub(crate) use level::{Levels, PlaceKind, counts};
pub(crate) use prefs::{
    NotificationPrefs, NotificationPrefsError, Preview, ReplyNotice, Setting, Switch,
};
pub(crate) use target::Target;
