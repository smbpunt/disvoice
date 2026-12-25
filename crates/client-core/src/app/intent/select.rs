//! Dropdown (F484): one at a time, in the whole client. The interface
//! draws a [`SelectView`](crate::app::SelectView) and sends these actions.

use std::borrow::Cow;

use super::Intent;

/// Which dropdown: a name of its own on the whole screen, given by the view
/// that builds it (the setting, and what it applies to: a channel, a
/// server). The model only compares it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SelectId(Cow<'static, str>);

impl SelectId {
    /// Dropdown named `name`.
    pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        Self(name.into())
    }

    /// Its name, for the identifiers of the drawn elements.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The list as it is when it opens. The keyboard and the clicks choose in
/// it; a dropdown whose list has changed since is no longer drawn open, so
/// a choice is always one of those on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectOpening {
    pub(crate) id: SelectId,
    /// What each value sends; `None` for one that cannot be chosen.
    pub(crate) choices: Vec<Option<Intent>>,
    /// Place of the current value; `None` when it is not in the list.
    pub(crate) current: Option<usize>,
}

/// Action on a dropdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectIntent {
    /// Click on a closed dropdown: opens it, in place of any other.
    Open(SelectOpening),
    /// Up arrow: the value above.
    Previous,
    /// Down arrow: the value below.
    Next,
    /// The pointer is on the value at this place.
    Highlight(usize),
    /// Click on the value at this place.
    Choose(usize),
    /// Enter: chooses the highlighted value.
    Confirm,
    /// Click outside the list, list no longer drawn, or current value chosen
    /// again: closes it, nothing else changes.
    Close,
}
