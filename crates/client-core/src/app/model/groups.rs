//! Groups on the model's side (F318 to F320): the panel of the
//! picker, what the manager does (add, remove, rename), leaving
//! after the question, and the discreet lines of the displayed group.
//! The server keeps every rule: the client only hides what it would
//! refuse, and says a refusal in the banner.

use disvoice_protocol::{
    ChannelId, ClientMessage, ConversationChange, ConversationName, ConversationUpdate,
    DirectRequest, ErrorCode, MessageId, UserId,
};

use super::super::command::{Command, Purpose};
use super::super::modal::Modal;
use super::super::states::ServerStates;
use super::AppModel;
use super::member_picker::PickFor;
use crate::i18n::{GroupLabel, GroupText};
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;

/// What a name typed is (F318): empty, the group has none.
pub(crate) fn parse_name(text: &str) -> Result<Option<ConversationName>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    ConversationName::new(text).map(Some).map_err(|_| ())
}

/// A discreet line of the displayed group (F320), under the message that
/// was the last loaded when it came; never kept in the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) after: Option<MessageId>,
    pub(crate) text: GroupText,
}

/// The line an update of a group gives, read in the state that already
/// applied it: those who left are named by their former nickname.
pub(crate) fn notice_of(state: &ServerState, update: &ConversationUpdate) -> Option<GroupText> {
    let parts = update.parts();
    let group = state.conversations().get(parts.channel_id)?;
    let named = |user: UserId| {
        group
            .participant(user)
            .map(|participant| &participant.nickname)
            .or_else(|| state.conversations().former(user))
            .map(ToString::to_string)
    };
    match parts.change {
        ConversationChange::Joined { user_id } => named(user_id).map(GroupText::Joined),
        ConversationChange::Left { user_id } => named(user_id).map(GroupText::Left),
        ConversationChange::Removed { user_id } => named(user_id).map(GroupText::Removed),
        // A name taken away has no line: the spec gives none.
        ConversationChange::Renamed => group
            .name()
            .map(|name| GroupText::Renamed(name.to_string())),
        ConversationChange::ManagerChanged | ConversationChange::StateChanged => None,
    }
}

impl AppModel {
    /// An action of a group refused: said in the banner; `forbidden` is
    /// the manager's rule there, not the admins'.
    pub(super) fn group_failed(&mut self, error: &RequestError) {
        if !manager_only(error) {
            return self.direct_failed(error);
        }
        self.say(|_| GroupLabel::ManagerOnly);
    }

    /// A group left my list: its question and its windows go (F319).
    pub(super) fn group_closed(&mut self, server: ServerId, channel: ChannelId) {
        self.modals.withdraw(&Modal::ConfirmLeave(server, channel));
        let open = self.picker().is_some_and(|picker| {
            picker.server == server && picker.purpose == PickFor::Add(channel)
        });
        if open {
            self.close_panel();
        }
    }

    /// The displayed group of `channel`, if I manage it.
    pub(super) fn managed(
        &self,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Option<ServerId> {
        let server = self.selected()?;
        let online = self.slot(server).is_some_and(super::Slot::is_online);
        let state = states.state(server)?;
        let manages = state
            .conversations()
            .get(channel)
            .is_some_and(|group| group.managed_by(state.user_id()));
        (online && manages).then_some(server)
    }

    /// "Leave the group": the question first (F319).
    pub(super) fn ask_leave(&mut self, channel: ChannelId, states: &dyn ServerStates) {
        let Some(server) = self.selected() else {
            return;
        };
        if !self.slot(server).is_some_and(super::Slot::is_online) {
            return;
        }
        let group = states
            .state(server)
            .and_then(|state| state.conversations().get(channel))
            .is_some_and(|group| group.kind() == disvoice_protocol::ConversationKind::Group);
        if group {
            self.modals.push(Modal::ConfirmLeave(server, channel));
        }
    }

    /// "Leave" of the question: the group goes by its
    /// `conversation_closed`.
    pub(super) fn leave_confirmed(&mut self) -> Vec<Command> {
        let Some(Modal::ConfirmLeave(server, channel)) = self.modals.front().cloned() else {
            return Vec::new();
        };
        self.modals.pop();
        vec![group_request(
            server,
            DirectRequest::LeaveConversation {
                channel_id: channel,
            },
        )]
    }

    /// An update of a group (F320): the line, if it is displayed.
    pub(super) fn group_updated(
        &mut self,
        server: ServerId,
        update: &ConversationUpdate,
        states: &dyn ServerStates,
    ) {
        let channel = update.parts().channel_id;
        if self.current() != Some((server, channel)) {
            return;
        }
        let Some(state) = states.state(server) else {
            return;
        };
        if let Some(text) = notice_of(state, update) {
            let after = state.messages(channel).last().map(|message| message.id);
            self.direct.notices.push(Notice { after, text });
        }
    }
}

/// Refused because only the manager may do it.
pub(super) fn manager_only(error: &RequestError) -> bool {
    *error == RequestError::Rejected(ErrorCode::Forbidden)
}

/// A request of the groups, whose refusal is said in the banner.
pub(super) fn group_request(server: ServerId, request: DirectRequest) -> Command {
    Command::Request {
        server,
        message: ClientMessage::Direct(request),
        purpose: Purpose::Group,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F318: an empty name removes it; a name on two lines is refused.
    #[test]
    fn a_name_typed_is_trimmed_empty_or_refused() {
        assert_eq!(parse_name("  "), Ok(None));
        assert_eq!(
            parse_name(" Jeux ").map(|name| name.map(|name| name.to_string())),
            Ok(Some("Jeux".to_owned()))
        );
        assert!(parse_name("deux\nlignes").is_err());
    }
}
