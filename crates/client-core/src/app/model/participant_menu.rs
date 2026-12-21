//! The menu of a participant of a group (F380): a right click on them,
//! in the right column, offers « Retirer du groupe » to the manager,
//! which asks first. The server keeps the rule: the client only hides
//! what it would refuse.

use disvoice_protocol::{ChannelId, ConversationKind, DirectRequest, UserId};

use super::super::command::Command;
use super::super::intent::ParticipantIntent;
use super::super::modal::Modal;
use super::super::states::ServerStates;
use super::AppModel;
use super::groups::group_request;
use crate::servers::ServerId;
use crate::state::ServerState;
use crate::state::conversations::ListedConversation;

/// May I remove `user` from this conversation: a group I manage, a
/// participant who is not me (F380).
pub(crate) fn may_remove(
    state: &ServerState,
    conversation: &ListedConversation,
    user: UserId,
) -> bool {
    let me = state.user_id();
    conversation.kind() == ConversationKind::Group
        && conversation.managed_by(me)
        && user != me
        && conversation.participant(user).is_some()
}

impl AppModel {
    /// Is the removal of `user` from `channel` allowed now, on `server`?
    fn removal_allowed(
        &self,
        (server, channel, user): (ServerId, ChannelId, UserId),
        states: &dyn ServerStates,
    ) -> bool {
        let online = self.slot(server).is_some_and(super::Slot::is_online);
        online
            && states
                .state(server)
                .and_then(|state| {
                    let group = state.conversations().get(channel)?;
                    Some(may_remove(state, group, user))
                })
                .unwrap_or(false)
    }

    /// Action on a participant of the displayed group (F380).
    pub(super) fn participant_intent(
        &mut self,
        action: ParticipantIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            ParticipantIntent::OpenMenu(channel, user) => {
                self.open_participant_menu(channel, user, states);
            }
            ParticipantIntent::Remove(channel, user) => self.ask_remove(channel, user, states),
            ParticipantIntent::ConfirmRemove => return self.remove_confirmed(states),
            // Closed already, like every menu, by any action.
            ParticipantIntent::CloseMenu => {}
        }
        Vec::new()
    }

    /// Right click on a participant of the displayed group: the menu
    /// opens for the manager, on someone else than themself.
    fn open_participant_menu(
        &mut self,
        channel: ChannelId,
        user: UserId,
        states: &dyn ServerStates,
    ) {
        let Some(server) = self.selected() else {
            return;
        };
        if self.removal_allowed((server, channel, user), states) {
            self.direct.participant_menu = Some((server, channel, user));
        }
    }

    /// « Retirer du groupe »: the question comes first (F380).
    fn ask_remove(&mut self, channel: ChannelId, user: UserId, states: &dyn ServerStates) {
        let Some(server) = self.selected() else {
            return;
        };
        if self.removal_allowed((server, channel, user), states) {
            self.modals
                .push(Modal::ConfirmRemove(server, channel, user));
        }
    }

    /// « Retirer » of the question: the request goes to the server, which
    /// decides (F318).
    fn remove_confirmed(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(Modal::ConfirmRemove(server, channel, user)) = self.modals.front().cloned() else {
            return Vec::new();
        };
        self.modals.pop();
        if !self.removal_allowed((server, channel, user), states) {
            return Vec::new();
        }
        vec![group_request(
            server,
            DirectRequest::RemoveParticipant {
                channel_id: channel,
                user_id: user,
            },
        )]
    }

    /// After an action or an event: the menu closes when a window opens
    /// over the chat, and the menu and the question close when the
    /// participant or the group is gone, or when I no longer manage it.
    pub(super) fn settle_removal(&mut self, states: &dyn ServerStates) {
        if let Some(spot) = self.direct.participant_menu
            && (!self.nothing_over_the_chat() || !self.removal_allowed(spot, states))
        {
            self.direct.participant_menu = None;
        }
        let stale: Vec<Modal> = self
            .modals
            .iter()
            .filter(|modal| match modal {
                Modal::ConfirmRemove(server, channel, user) => {
                    !self.removal_allowed((*server, *channel, *user), states)
                }
                Modal::Fingerprint(_)
                | Modal::InviteMismatch(_)
                | Modal::Password(_)
                | Modal::ConfirmRemoval(_)
                | Modal::ConfirmLeave(..)
                | Modal::ServerPhoto(_)
                | Modal::OpenLink(_) => false,
            })
            .cloned()
            .collect();
        for modal in &stale {
            self.modals.withdraw(modal);
        }
    }
}
