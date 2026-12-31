//! What the administration page asks before a change (F596, F609, F614): a
//! window over the page, kept here like the card of a member.

use super::super::super::intent::{AdminIntent, Intent};
use super::AdminPanel;
use crate::i18n::Translated;

/// The question, in both languages, and what "yes" does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Question {
    pub(crate) title: Translated,
    /// What the change does, one paragraph each.
    pub(crate) lines: Vec<Translated>,
    /// Name of the button that says yes.
    pub(crate) agree: Translated,
    /// What this button sends.
    pub(crate) confirm: AdminIntent,
}

impl Question {
    /// Under it, nothing of the page answers.
    pub(crate) fn accepts(&self, intent: &Intent) -> bool {
        matches!(intent, Intent::Admin(action) if *action == self.confirm)
    }
}

impl AdminPanel {
    /// Asks this question, in place of the one shown if there is one. The card
    /// of a member closes; so do, once the action or the event that asks is
    /// over, an open dropdown, a name being changed and what waited for a
    /// second press.
    // Only the tests ask one until T274.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn ask(&mut self, question: Question) {
        self.card = None;
        self.question = Some(Box::new(question));
    }

    /// `action` is about to be sent: the question it says yes to closes, like
    /// any confirmation. The server may answer with another one.
    pub(crate) fn agreed(&mut self, action: &AdminIntent) {
        self.question.take_if(|asked| asked.confirm == *action);
    }

    /// Is something over the page?
    pub(crate) fn covered(&self) -> bool {
        self.card.is_some() || self.question.is_some()
    }
}
