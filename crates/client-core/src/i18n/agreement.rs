//! What the administration page asks before a change (F596, F609, F614): the
//! channels that more people would see, those kept for less time, those that a
//! deleted role closes.

use disvoice_protocol::{CleanupCount, Retention};

use super::{Lang, en, fr};

/// Words of the question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgreementLabel {
    /// In place of the roles that see a channel: none.
    AdminsAlone,
    /// A role that is not known here (any more).
    SomeRole,
    /// A channel that is not known here (any more).
    SomeChannel,
    /// Agreed to, but the change would by now do something else.
    Renewed,
    /// Says yes to a move.
    Move,
}

impl AgreementLabel {
    /// Text in the given language.
    pub(crate) fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::agreement::label(self),
            Lang::En => en::agreement::label(self),
        }
    }
}

/// The channels a sentence is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shown {
    /// This one alone, by its name.
    One(String),
    /// So many.
    Several(u32),
}

/// Sentence of the question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AgreementText {
    /// More people would see these channels (F609).
    Opened(Shown),
    /// These channels would be kept for less time (F614).
    Shortened(Shown),
    /// Some members would no longer see these channels (F596).
    Closed(Shown),
    /// Consequences that only a newer version can show.
    Unknown,
    /// Title of the deletion of this role.
    DeleteRole(String),
    /// How many members lose the role.
    Holders(u64),
    /// What is true now.
    Today(String),
    /// What would be.
    Then(String),
    /// How long a channel is kept; `None`: that one does not change.
    Kept {
        /// Files.
        files: Option<Retention>,
        /// Messages.
        messages: Option<Retention>,
    },
    /// What would leave at once, an estimate.
    Leaving(CleanupCount),
    /// So many other channels, not listed.
    More(u32),
}

impl AgreementText {
    /// Text in the given language.
    pub(crate) fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::agreement::text(self),
            Lang::En => en::agreement::text(self),
        }
    }
}
