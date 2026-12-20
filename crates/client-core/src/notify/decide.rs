//! "Does this message warn me?" (F341 to F344, F347, F360): the one rule
//! that decides, for a message received live, whether a notification of
//! the system shows and which sound it plays. Pure; the model gathers
//! what it needs and carries out what it decides.

use disvoice_protocol::Status;

use super::Level;
use super::prefs::{ReplyNotice, Switch};
use crate::app::{Addressing, MessagePlace, message_cue};
use crate::audio::CueKind;
use crate::desktop::QuietMode;

/// Who wrote the message, as I see them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Author {
    /// Myself: nothing ever warns me of my own message.
    Me,
    /// Another member.
    Other,
    /// A member I blocked (F335).
    Blocked,
}

/// What the message calls me by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Calls {
    /// It mentions me by `@nickname`.
    pub(crate) me: bool,
    /// It carries `@all` (in a channel only).
    pub(crate) everyone: bool,
    /// It replies to one of my messages.
    pub(crate) reply: bool,
}

/// Where I stand when the message arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sight {
    /// The window of the client is in the foreground.
    pub(crate) foreground: bool,
    /// The place of the message is the one displayed.
    pub(crate) displayed: bool,
}

/// The boxes of the "Notifications" tab that the rule reads (F349).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Settings {
    /// "System notifications".
    pub(crate) system: Switch,
    /// "Notify me for @all".
    pub(crate) everyone: Switch,
    /// "Notify me when someone replies to my messages" (F216).
    pub(crate) replies: ReplyNotice,
    /// "Mute message sounds when the system is in "Do not disturb"" (F344).
    pub(crate) quiet_sounds: Switch,
}

/// A message received live, and what it meets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Incoming {
    pub(crate) place: MessagePlace,
    pub(crate) author: Author,
    pub(crate) calls: Calls,
    /// Level of its place, inherited or not (F342).
    pub(crate) level: Level,
    pub(crate) sight: Sight,
    /// My chosen status.
    pub(crate) status: Status,
    /// The system's "Do not disturb" mode, as last read; inactive where
    /// the client cannot read it.
    pub(crate) quiet: QuietMode,
    pub(crate) settings: Settings,
}

/// What a message gives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Decision {
    /// A notification of the system, always silent (F347).
    pub(crate) notify: bool,
    /// The message's sound, which `cue_allowed` lets play or not ("Do not
    /// disturb", switches, headset).
    pub(crate) cue: Option<CueKind>,
}

/// The decision for a message received live (F341 to F344, F360). Never
/// for one's own message; nothing, notification or sound, for a place set
/// to "Nothing", for the place displayed while the window is in front, or
/// for a member I blocked in a conversation (in a channel the block
/// changes nothing). A place set to "Mentions only" warns only for my
/// `@nickname`, `@all`, and a reply if its box is ticked. "Notify me for
/// `@all`" governs the notification only: `@all` keeps its "Mention"
/// sound (F115, F358). The notification also needs "System
/// notifications" ticked and a status other than "Do not disturb"; one
/// message, one notification at most, and one sound. The system's "Do not
/// disturb" mode, with its box ticked, stops the sound alone: the
/// notification is still handed to the system, which holds it back.
pub(crate) fn decide(incoming: &Incoming) -> Decision {
    let blocked = match (incoming.author, incoming.place) {
        (Author::Me, _) | (Author::Blocked, MessagePlace::Conversation) => true,
        (Author::Other, _) | (Author::Blocked, MessagePlace::Channel) => false,
    };
    let in_view = incoming.sight.foreground && incoming.sight.displayed;
    if blocked || in_view || incoming.level == Level::Nothing {
        return Decision::default();
    }
    let settings = incoming.settings;
    let heard = addressed(incoming.calls, Switch::On, settings.replies);
    let shown = addressed(incoming.calls, settings.everyone, settings.replies);
    let notify = settings.system == Switch::On && incoming.status != Status::DoNotDisturb;
    let muted = settings.quiet_sounds == Switch::On && incoming.quiet == QuietMode::Active;
    Decision {
        notify: notify && warns(incoming.level, shown),
        cue: (!muted && warns(incoming.level, heard)).then(|| message_cue(incoming.place, heard)),
    }
}

/// Does a message so addressed warn at this level (F343)?
fn warns(level: Level, addressed: Addressing) -> bool {
    match level {
        Level::All => true,
        Level::Mentions => addressed == Addressing::Me,
        Level::Nothing => false,
    }
}

/// Does the message call me: my `@nickname`, `@all` when `everyone` lets
/// it, or a reply to me with the box of F216 ticked (F115, F215, F341)?
fn addressed(calls: Calls, everyone: Switch, replies: ReplyNotice) -> Addressing {
    let everyone = calls.everyone && everyone == Switch::On;
    let reply = calls.reply && replies == ReplyNotice::On;
    if calls.me || everyone || reply {
        Addressing::Me
    } else {
        Addressing::Others
    }
}

#[cfg(test)]
#[path = "decide_tests.rs"]
mod tests;
