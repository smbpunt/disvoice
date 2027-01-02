//! « Voir comme » (F610): what a role or a member may do in a channel, and why.

use disvoice_protocol::ChannelAction;

use super::{Lang, en, fr};

/// Words of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeeAsLabel {
    /// Title of the page, and the eye that opens it.
    Title,
    /// It changes nothing and warns nobody.
    Hint,
    /// Back to the list of the tab.
    Back,
    /// Title of the choice of a channel.
    Channel,
    /// Title of the choice of a role or a member.
    Subject,
    /// A member whose name is not known here.
    SomeMember,
    /// Asked for, not answered yet.
    Reading,
    /// They may.
    Yes,
    /// They may not.
    No,
    /// Name of an action.
    Action(ChannelAction),
}

impl SeeAsLabel {
    /// Text in the given language.
    pub(crate) fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::see_as::label(self),
            Lang::En => en::see_as::label(self),
        }
    }
}

/// Sentence of the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SeeAsText {
    /// A role among the choices, apart from the members.
    Role(String),
    /// It could not be read, for this reason.
    Failed(String),
}

impl SeeAsText {
    /// Text in the given language.
    pub(crate) fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::see_as::text(self),
            Lang::En => en::see_as::text(self),
        }
    }
}

/// Where the list of an action is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SeeAsPlace {
    /// For the whole server.
    Server,
    /// In the category of the channel; `None`: its name is not known here.
    Category(Option<String>),
    /// In the channel itself.
    Channel,
}

/// Why an action is allowed, or not. The roles of a list that is empty: the
/// admins alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SeeAsReason {
    /// An admin may do everything.
    Admin,
    /// Thanks to this role.
    Thanks(String, SeeAsPlace),
    /// Moved into a voice channel they do not see.
    Moved,
    /// One of these roles is needed.
    Needs(Vec<String>, SeeAsPlace),
    /// They do not see the channel: one of these roles is needed.
    Unseen(Vec<String>, SeeAsPlace),
    /// Music and videos are off for the whole server.
    SwitchedOff,
    /// For a reason that only a newer version knows.
    Unknown,
}

impl SeeAsReason {
    /// Text in the given language.
    pub(crate) fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::see_as::reason(self),
            Lang::En => en::see_as::reason(self),
        }
    }
}

/// « A », « A ou B », « A, B ou C », with this word before the last.
pub(super) fn one_of(names: &[String], or: &str) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => format!("{} {or} {last}", first.join(", ")),
    }
}
