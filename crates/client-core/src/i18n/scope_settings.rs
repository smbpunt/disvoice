//! Settings of the server, of a category or of a channel (F604, F611, F612).
//! A role never "inherits": it "also has the rights of" another one.

use super::{Lang, en, fr};

/// What is right above a place: what it follows without a value of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Above {
    /// The category of the channel.
    Category,
    /// The server.
    Server,
}

/// Words of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScopeLabel {
    /// Name of the settings of the server.
    AllChannels,
    /// Under that name.
    Starting,
    /// Tooltip of the gear of « Tous les canaux ».
    ServerGear,
    /// Tooltip of the gear of a category.
    CategoryGear,
    /// First part: who may do what.
    Who,
    /// Second part.
    Others,
    /// Under the lists of roles.
    AdminsAlways,
    /// The server was not read yet.
    Reading,
    /// Origin of a value: the server.
    FromServer,
    /// Tooltip of the arrow that gives a value back.
    GiveBack(Above),
    /// Gives every value back.
    GiveAllBack(Above),
}

impl ScopeLabel {
    /// Text in the given language.
    pub(crate) fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::scope_settings::label(self),
            Lang::En => en::scope_settings::label(self),
        }
    }
}

/// Sentence of the settings, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScopeText {
    /// First choice of a setting: what is above, with its value now.
    As(Above, String),
    /// A role ticked, and how many others that gives it to.
    RoleAnd(String, usize),
    /// Why a role is ticked without a press: the one whose rights it has too.
    AlsoRightsOf(String),
    /// The only channel that does not follow.
    Except(String),
    /// How many do not follow.
    ExceptSeveral(u32),
    /// Tooltip of a gear, with its number of own values.
    GearWithOwn(String, u64),
    /// The settings could not be read.
    Failed(String),
}

impl ScopeText {
    /// Text in the given language.
    pub(crate) fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::scope_settings::text(self),
            Lang::En => en::scope_settings::text(self),
        }
    }
}
