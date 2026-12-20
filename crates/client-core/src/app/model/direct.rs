//! Direct messages on the model's side (F322 to F325, F378): the pages of
//! my conversations, "See more", "Hide", and "Send a direct message" from
//! a card, which shows our conversation. The list itself, its unread and
//! its messages are the server state's (`state::conversations`).

use std::collections::HashSet;

use disvoice_protocol::{
    ChannelFormatting, ChannelId, ClientMessage, ConversationCursor, ConversationKind,
    DirectAvailability, DirectEvent, DirectRequest, HistoryState, ServerMessage, UserId,
};

use super::super::command::{Asked, Command, Purpose};
use super::super::intent::DirectIntent;
use super::super::states::ServerStates;
use super::bodies::excerpts::Excerpts;
use super::bodies::marked::marked;
use super::member_card::rights::{CardAction, direct_availability};
use super::member_picker::PickFor;
use super::{AppModel, Pane};
use crate::i18n::{ConnectionText, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::{DirectChoice, ServerState};

/// What the model follows of the direct messages.
#[derive(Debug, Clone, Default)]
pub(crate) struct DirectMemory {
    /// Servers synchronized whose first page of conversations has not
    /// come yet: the conversation they displayed waits for it.
    awaiting: HashSet<ServerId>,
    /// Servers with a page asked: one at a time.
    asking: HashSet<ServerId>,
    /// Excerpts of the last messages of the displayed server's rows
    /// (F193, F323).
    pub(crate) excerpts: Excerpts,
    /// Who writes, and my last signals (F327).
    pub(crate) typing: super::typing::Typing,
    /// Discreet lines of the displayed group (F320), forgotten when it
    /// is no longer displayed or its history is read again.
    pub(crate) notices: Vec<super::groups::Notice>,
    /// The menu of a participant, open on a server's group (F380).
    pub(crate) participant_menu: Option<(ServerId, ChannelId, UserId)>,
}

impl AppModel {
    /// The server is synchronized: its first page of conversations is
    /// asked, its displayed conversation waits for it.
    pub(super) fn conversations_synchronized(&mut self, server: ServerId) -> Vec<Command> {
        self.direct.awaiting.insert(server);
        self.direct.asking.remove(&server);
        // The history is read again: the discreet lines go (F320), and
        // who wrote before is unknown.
        self.direct.typing.forget(server);
        if self.current().is_some_and(|(shown, _)| shown == server) {
            self.direct.notices.clear();
        }
        self.fetch_conversations(server, None)
    }

    /// Does the displayed place of `server` wait for the first page of
    /// conversations, unknown until then?
    pub(super) fn awaits_conversations(&self, server: ServerId) -> bool {
        self.direct.awaiting.contains(&server)
    }

    /// Action of the "Direct messages" section of the displayed server,
    /// of its groups or of the member picker.
    pub(super) fn direct_intent(
        &mut self,
        action: DirectIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            DirectIntent::More | DirectIntent::Hide(_) => self.section_intent(action, states),
            DirectIntent::NewConversation => {
                self.open_member_picker(PickFor::New, states);
                Vec::new()
            }
            DirectIntent::AddParticipants(channel) => {
                self.open_member_picker(PickFor::Add(channel), states);
                Vec::new()
            }
            DirectIntent::Pick(user) => {
                self.picker_pick(user, states);
                Vec::new()
            }
            DirectIntent::ConfirmPick => self.picker_confirmed(),
            DirectIntent::Participant(action) => self.participant_intent(action, states),
            DirectIntent::Rename(channel) => {
                self.open_rename(channel, states);
                Vec::new()
            }
            DirectIntent::ConfirmRename => self.rename_confirmed(),
            DirectIntent::Leave(channel) => {
                self.ask_leave(channel, states);
                Vec::new()
            }
            DirectIntent::ConfirmLeave => self.leave_confirmed(),
            DirectIntent::Block(server, user) => {
                self.choose_block(server, DirectChoice::Block(user), states)
            }
            DirectIntent::Unblock(server, user) => {
                self.choose_block(server, DirectChoice::Unblock(user), states)
            }
        }
    }

    /// "See more" and "Hide" of the section.
    fn section_intent(&mut self, action: DirectIntent, states: &dyn ServerStates) -> Vec<Command> {
        let Some(server) = self.selected() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let conversations = state.conversations();
        match action {
            DirectIntent::More => match conversations.pages() {
                Some(HistoryState::More) => {
                    let cursor = conversations.cursor();
                    self.fetch_conversations(server, cursor)
                }
                Some(HistoryState::Complete) | None => Vec::new(),
            },
            DirectIntent::Hide(channel) if conversations.get(channel).is_some() => {
                vec![Command::Request {
                    server,
                    message: ClientMessage::Direct(DirectRequest::HideConversation {
                        channel_id: channel,
                    }),
                    purpose: Purpose::HideConversation,
                }]
            }
            DirectIntent::Hide(_)
            | DirectIntent::NewConversation
            | DirectIntent::AddParticipants(_)
            | DirectIntent::Pick(_)
            | DirectIntent::ConfirmPick
            | DirectIntent::Participant(_)
            | DirectIntent::Rename(_)
            | DirectIntent::ConfirmRename
            | DirectIntent::Leave(_)
            | DirectIntent::ConfirmLeave
            | DirectIntent::Block(..)
            | DirectIntent::Unblock(..) => Vec::new(),
        }
    }

    /// "Send a direct message" of another's card (F378): the card closes,
    /// our conversation is asked, shown on its answer; greyed, nothing.
    pub(super) fn send_direct(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let open = self
            .card()
            .is_some_and(|card| direct_availability(card) == DirectAvailability::Available);
        if !open || !self.card_offers(CardAction::SendDirect, states) {
            return Vec::new();
        }
        let Some((server, user)) = self.card().map(|card| (card.server, card.user)) else {
            return Vec::new();
        };
        self.close_panel();
        vec![Command::Ask {
            server,
            message: ClientMessage::Direct(DirectRequest::OpenDirect { user_id: user }),
            asked: Asked::OpenDirect,
        }]
    }

    /// Answer of a page of conversations, already in the state: the next
    /// one is asked while a conversation whose unread `welcome` announced
    /// is still missing (F324); the displayed conversation that waited is
    /// shown, or replaced if it is gone.
    pub(super) fn conversations_answered(
        &mut self,
        server: ServerId,
        result: Result<ServerMessage, RequestError>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.direct.asking.remove(&server);
        let waited = self.direct.awaiting.remove(&server);
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let mut commands = match result {
            Ok(_) if state.conversations().awaits_announced() => {
                let cursor = state.conversations().cursor();
                self.fetch_conversations(server, cursor)
            }
            Ok(_) => Vec::new(),
            Err(error) => {
                tracing::debug!("conversations not listed: {error}");
                Vec::new()
            }
        };
        if waited {
            let shown = self.current();
            self.ensure_channel(server, states);
            self.shown_changed(shown);
            if self.selected() == Some(server) {
                commands.extend(self.refresh_current(states));
            }
        }
        commands
    }

    /// Answer of `open_direct` (F322): our conversation, already in my
    /// list, is shown on its server; a refusal is said in the banner.
    pub(super) fn direct_opened(
        &mut self,
        server: ServerId,
        result: Result<ServerMessage, RequestError>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match result {
            Ok(ServerMessage::Direct(DirectEvent::Conversation { conversation, .. })) => {
                self.show_conversation(server, conversation.parts().channel_id, states)
            }
            Ok(other) => {
                tracing::debug!("unexpected answer to open_direct: {other:?}");
                Vec::new()
            }
            Err(error) => {
                self.direct_failed(&error);
                Vec::new()
            }
        }
    }

    /// Shows a listed conversation of `server`, as a click on its row.
    fn show_conversation(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let listed = states
            .state(server)
            .is_some_and(|state| state.conversations().get(channel).is_some());
        if !listed {
            return Vec::new();
        }
        let shown = self.current();
        if let Some(slot) = self.slot_mut(server) {
            slot.show(channel, Pane::Chat);
        }
        let mut commands = self.select_server(server, states);
        self.shown_changed(shown);
        commands.extend(self.settle_thread(states));
        commands
    }

    /// A direct message request refused: the banner says why.
    pub(super) fn direct_failed(&mut self, error: &RequestError) {
        let zone = self.zone;
        let error = error.clone();
        self.notice = Some(Translated::new(move |lang| {
            ConnectionText::Request(error.clone(), zone).text(lang)
        }));
    }

    /// An event of my conversations, already in the state: a message in a
    /// place I do not know asks the first page again (a conversation
    /// beyond the pages read, which comes first now), as does any event
    /// while the first page failed; a conversation closed elsewhere is no
    /// longer displayed (F325).
    pub(super) fn conversation_event(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let mut commands = if unknown(state, message) && !self.awaits_conversations(server) {
            self.fetch_conversations(server, None)
        } else {
            Vec::new()
        };
        let me = state.user_id();
        if let ServerMessage::MessageCreated { message } = message {
            let place = (server, message.channel_id);
            self.direct.typing.sent_message(place, message.author_id);
        }
        let ServerMessage::Direct(event) = message else {
            return commands;
        };
        match event {
            DirectEvent::ConversationClosed { channel_id } => {
                commands.extend(self.conversation_closed(server, *channel_id, states));
            }
            DirectEvent::ConversationUpdated(update) => self.group_updated(server, update, states),
            DirectEvent::ServerFeaturesChanged { .. } => {
                commands.extend(self.features_changed(server, states));
            }
            DirectEvent::Typing {
                channel_id,
                user_id,
            } if *user_id != me => self.typing_received(server, *channel_id, *user_id),
            DirectEvent::Typing { .. }
            | DirectEvent::Conversation { .. }
            | DirectEvent::Conversations { .. }
            | DirectEvent::ConversationOpened { .. }
            | DirectEvent::ReadReceipt { .. }
            | DirectEvent::BlockedUsers { .. }
            | DirectEvent::Members { .. }
            | DirectEvent::ServerPhotoChanged { .. } => {}
        }
        commands
    }

    /// A conversation closed elsewhere is no longer displayed (F325).
    fn conversation_closed(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if let Some(slot) = self.slot_mut(server) {
            slot.fetched.remove(&channel);
            slot.loading.remove(&channel);
        }
        self.group_closed(server, channel);
        self.ensure_channel(server, states);
        let mut commands: Vec<Command> = self
            .drop_conversation_level(server, channel)
            .into_iter()
            .collect();
        if self.selected() == Some(server) {
            commands.extend(self.refresh_current(states));
        }
        commands
    }

    /// Excerpts of the last messages of the displayed server's rows,
    /// parsed once per text (F193, F323).
    pub(super) fn sync_direct_excerpts(&mut self, states: &dyn ServerStates) {
        let Some(state) = self.selected().and_then(|server| states.state(server)) else {
            return;
        };
        self.direct.excerpts.sync(
            ChannelFormatting::Enabled,
            state
                .conversations()
                .list()
                .iter()
                .filter_map(|conversation| conversation.last_message())
                .map(|last| {
                    let content = &last.content;
                    (
                        last.id,
                        marked(content.body_text(), content.mention_spans()),
                    )
                }),
        );
    }

    /// My list started over (F340): its first page is asked again, even
    /// with an older one on its way, whose answer comes first.
    pub(super) fn conversations_again(&mut self, server: ServerId) -> Vec<Command> {
        self.direct.asking.remove(&server);
        self.fetch_conversations(server, None)
    }

    /// Asks a page of my conversations, unless one is on its way.
    fn fetch_conversations(
        &mut self,
        server: ServerId,
        before: Option<ConversationCursor>,
    ) -> Vec<Command> {
        if !self.direct.asking.insert(server) {
            return Vec::new();
        }
        vec![Command::Ask {
            server,
            message: ClientMessage::Direct(DirectRequest::FetchConversations { before }),
            asked: Asked::Conversations,
        }]
    }
}

/// Does `message` call for the first page of my conversations? A message
/// in a place I do not know, or any event of direct messages while that
/// page is missing; not a change of the features, which asks its own
/// (F340), nor anything where direct messages are disabled.
fn unknown(state: &ServerState, message: &ServerMessage) -> bool {
    if let ServerMessage::MessageCreated { message } = message {
        let place = message.channel_id;
        return !state.has_place(place) && !state.conversations().knows(place);
    }
    let ServerMessage::Direct(event) = message else {
        return false;
    };
    !matches!(event, DirectEvent::ServerFeaturesChanged { .. })
        && state.serves(ConversationKind::Direct)
        && state.conversations().pages().is_none()
}
