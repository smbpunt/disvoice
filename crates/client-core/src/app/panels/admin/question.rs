//! What the administration page asks before a change (F596, F609, F614): a
//! window over the page, kept here like the card of a member.

use disvoice_protocol::Impact;

use super::super::super::intent::{AdminIntent, Intent};
use super::super::super::model::admin::agreement::Change;
use super::super::super::model::admin::moves::ChannelOrder;
use super::AdminPanel;

/// The change that waits for an agreement, and what it would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Question {
    /// What "yes" sends again.
    pub(crate) change: Change,
    /// What the server says it would do.
    pub(crate) impact: Impact,
    /// The channels as they were when it was asked, to find the place of one
    /// that moves.
    pub(crate) order: Option<ChannelOrder>,
    /// It was agreed to, but would by now do something else.
    pub(crate) renewed: bool,
}

impl Question {
    /// Under it, nothing of the page answers.
    pub(crate) fn accepts(&self, intent: &Intent) -> bool {
        *intent == Intent::Admin(self.yes())
    }

    /// What its "yes" sends.
    pub(crate) fn yes(&self) -> AdminIntent {
        AdminIntent::Agree(self.impact.id)
    }
}

impl AdminPanel {
    /// Asks this question, in place of the one shown about the same change; that
    /// of another change waits for its turn. The card
    /// of a member closes; so do, once the action or the event that asks is
    /// over, an open dropdown, a name being changed and what waited for a
    /// second press.
    pub(crate) fn ask(&mut self, question: Question) {
        self.card = None;
        let same = |asked: &Question| asked.change.is_same(&question.change);
        if self.question.as_ref().is_none_or(|asked| same(asked)) {
            self.question = Some(Box::new(question));
        } else {
            self.later.retain(|asked| !same(asked));
            self.later.push(question);
        }
    }

    /// The question shown is over: the next one takes its place. `None` without
    /// any.
    pub(crate) fn end_question(&mut self) -> Option<Question> {
        let next = (!self.later.is_empty()).then(|| Box::new(self.later.remove(0)));
        std::mem::replace(&mut self.question, next).map(|ended| *ended)
    }

    /// Is something over the page?
    pub(crate) fn covered(&self) -> bool {
        self.card.is_some() || self.question.is_some()
    }

    /// Is the tab shown, with nothing over it nor in its place?
    pub(crate) fn tab_in_sight(&self) -> bool {
        !self.covered() && self.see_as.is_none()
    }
}
