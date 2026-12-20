//! Notifications (F341 to F349): the boxes of the "Notifications" tab,
//! the "Notifications" menu of a server or a place, and what the system
//! tells of them.

use disvoice_protocol::ChannelId;

use crate::desktop::Authorization;
use crate::notify::Level;

/// What a level is set on, in the displayed server (F342).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LevelTarget {
    /// The server itself: its menu (F65).
    Server,
    /// One of its channels or conversations: right click on it.
    Place(ChannelId),
}

/// Action on the notifications.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NotifyIntent {
    /// "System notifications" (F349).
    ToggleSystem,
    /// "Notify me for @all" (F341).
    ToggleEveryone,
    /// "Notify me when someone replies to my messages" (F216).
    ToggleReplies,
    /// "Hide the preview" (F345).
    TogglePreview,
    /// "Mute message sounds when the system is in "Do not disturb"" (F344).
    ToggleQuietSounds,
    /// "Default level" (F342).
    DefaultLevel(Level),
    /// "Open the system's settings" (F348).
    OpenSystemSettings,
    /// Opens the "Notifications" menu of the displayed server or of one
    /// of its places (F342).
    OpenMenu(LevelTarget),
    /// A level chosen in that menu.
    SetLevel(LevelTarget, Level),
    /// The authorization, as the system says (F348).
    Authorization(Authorization),
    /// A click on a notification, by its key (F346): the interface has
    /// brought the window back.
    Clicked(String),
}
