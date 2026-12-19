//! Groups on the model's side (F318 to F320): the panel of the picker or
//! of the name, what the manager does (add, remove, rename), leaving
//! after the question, and the discreet lines of the displayed group.
//! The server keeps every rule: the client only hides what it would
//! refuse, and says a refusal in the banner.

use disvoice_protocol::{
    ChannelId, ClientMessage, ConversationChange, ConversationName, ConversationUpdate,
    DirectRequest, ErrorCode, MessageId, UserId,
};

use super::super::command::{Command, Purpose};
use super::super::field_text::{Changes, FieldText};
use super::super::modal::Modal;
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::AppModel;
use super::member_picker::{MemberPicker, PickFor};
use crate::i18n::{GroupLabel, GroupText, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;

/// The panel of the groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GroupPanel {
    /// The member picker (F321).
    Pick(MemberPicker),
    /// The name of a group, typed by its manager (F318).
    Name(GroupName),
}

impl GroupPanel {
    /// Something typed or ticked: an outside click keeps the panel.
    pub(crate) fn changes(&self) -> Changes {
        match self {
            Self::Pick(picker) => picker.changes(),
            Self::Name(name) => name.name.changes(),
        }
    }
}

/// The window of a group's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GroupName {
    pub(crate) server: ServerId,
    pub(crate) channel: ChannelId,
    pub(crate) name: FieldText,
    /// The name typed was refused before being sent.
    pub(crate) invalid: bool,
}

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
    /// The open panel of the groups.
    pub(crate) fn group_panel(&self) -> Option<&GroupPanel> {
        match &self.panel {
            Some(Panel::Group(panel)) => Some(panel),
            Some(Panel::Settings(_) | Panel::Admin(_) | Panel::Token(_) | Panel::MemberCard(_))
            | None => None,
        }
    }

    pub(super) fn group_panel_mut(&mut self) -> Option<&mut GroupPanel> {
        match &mut self.panel {
            Some(Panel::Group(panel)) => Some(panel),
            Some(Panel::Settings(_) | Panel::Admin(_) | Panel::Token(_) | Panel::MemberCard(_))
            | None => None,
        }
    }

    /// An action of a group refused: said in the banner; `forbidden` is
    /// the manager's rule there, not the admins'.
    pub(super) fn group_failed(&mut self, error: &RequestError) {
        if *error != RequestError::Rejected(ErrorCode::Forbidden) {
            return self.direct_failed(error);
        }
        self.notice = Some(Translated::new(|lang| {
            GroupLabel::ManagerOnly.text(lang).to_owned()
        }));
    }

    /// A group left my list: its question and its windows go (F319).
    pub(super) fn group_closed(&mut self, server: ServerId, channel: ChannelId) {
        self.modals.withdraw(&Modal::ConfirmLeave(server, channel));
        let open = match self.group_panel() {
            Some(GroupPanel::Pick(picker)) => {
                picker.server == server && picker.purpose == PickFor::Add(channel)
            }
            Some(GroupPanel::Name(name)) => name.server == server && name.channel == channel,
            None => false,
        };
        if open {
            self.close_panel();
        }
    }

    /// The displayed group of `channel`, if I manage it.
    fn managed(&self, channel: ChannelId, states: &dyn ServerStates) -> Option<ServerId> {
        let server = self.selected()?;
        let online = self.slot(server).is_some_and(super::Slot::is_online);
        let state = states.state(server)?;
        let manages = state
            .conversations()
            .get(channel)
            .is_some_and(|group| group.managed_by(state.user_id()));
        (online && manages).then_some(server)
    }

    /// "Remove" of the manager (F318).
    pub(super) fn remove_participant(
        &mut self,
        channel: ChannelId,
        user: UserId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(server) = self.managed(channel, states) else {
            return Vec::new();
        };
        vec![group_request(
            server,
            DirectRequest::RemoveParticipant {
                channel_id: channel,
                user_id: user,
            },
        )]
    }

    /// "Rename" of the manager: the window opens on the current name.
    pub(super) fn open_rename(&mut self, channel: ChannelId, states: &dyn ServerStates) {
        let Some(server) = self.managed(channel, states) else {
            return;
        };
        let current = states
            .state(server)
            .and_then(|state| state.conversations().get(channel))
            .and_then(|group| group.name().map(ToString::to_string))
            .unwrap_or_default();
        self.panel = Some(Panel::Group(Box::new(GroupPanel::Name(GroupName {
            server,
            channel,
            name: FieldText::written(&current, &mut self.revisions),
            invalid: false,
        }))));
    }

    /// The name typed.
    pub(super) fn group_name_typed(&mut self, text: String) {
        if let Some(GroupPanel::Name(name)) = self.group_panel_mut() {
            name.name.edited(text);
            name.invalid = false;
        }
    }

    /// The name validated: sent, the window closes; refused before
    /// being sent, it stays and says so.
    pub(super) fn rename_confirmed(&mut self) -> Vec<Command> {
        let Some(GroupPanel::Name(name)) = self.group_panel_mut() else {
            return Vec::new();
        };
        let Ok(parsed) = parse_name(name.name.text()) else {
            name.invalid = true;
            return Vec::new();
        };
        let (server, channel) = (name.server, name.channel);
        self.close_panel();
        vec![group_request(
            server,
            DirectRequest::RenameConversation {
                channel_id: channel,
                name: parsed,
            },
        )]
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

/// A request of the groups, whose refusal is said in the banner.
fn group_request(server: ServerId, request: DirectRequest) -> Command {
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
