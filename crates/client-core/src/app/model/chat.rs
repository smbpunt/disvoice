//! Channels and chat: displayed channel (F06, F11), history by pages of 50
//! going back (F32), sending, editing and deleting (F30, F33, F34),
//! marking as read (F35), parsed text kept and revealed spoilers
//! (F190 to F194, F200).

use std::ops::Range;

use disvoice_protocol::{
    ChannelFormatting, ChannelId, ChannelKind, ClientMessage, FileIds, HistoryAnchor, MessageId,
    OutgoingContent,
};

use super::super::command::{Command, Purpose};
use super::super::composer::{FormatButton, Outgoing, SentReply};
use super::super::states::ServerStates;
use super::bodies::marked::marked;
use super::jump::fetch;
use super::{AppModel, Pane, Slot};
use crate::i18n::{ChatText, ConnectionText, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::{PlaceInfo, ServerState};

impl AppModel {
    /// Displays the chat of a channel of the displayed server, voice room included:
    /// the call continues, reduced to its bar (F184); or one of my
    /// conversations, from its row (F323).
    pub(super) fn select_channel(
        &mut self,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(server) = self.selected() else {
            return Vec::new();
        };
        let exists = states
            .state(server)
            .is_some_and(|state| state.has_place(channel));
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        if !exists {
            return Vec::new();
        }
        slot.show(channel, Pane::Chat);
        self.refresh_current(states)
    }

    /// Gives a displayed place to the server if it has none (or no longer): the
    /// first text channel, otherwise the first channel.
    pub(super) fn ensure_channel(&mut self, server: ServerId, states: &dyn ServerStates) {
        let Some(state) = states.state(server) else {
            return;
        };
        // A conversation displayed before a reconnection waits for the
        // first page of my conversations (F323).
        let waits = self.awaits_conversations(server);
        let Some(slot) = self.slot_mut(server) else {
            return;
        };
        let channels = state.channels();
        if slot
            .channel
            .is_some_and(|current| waits || state.has_place(current))
        {
            return;
        }
        slot.channel = channels
            .iter()
            .find(|channel| channel.kind == ChannelKind::Text)
            .or_else(|| channels.first())
            .map(|channel| channel.id);
        slot.pane = Pane::Chat;
        slot.fetched.clear();
    }

    /// Displayed channel: first history page if it has not been
    /// requested, then marking as read, except behind the call view, which
    /// hides its chat (F181), or with the window out of the foreground
    /// (F324).
    pub(super) fn refresh_current(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        if !slot.is_online() {
            return Vec::new();
        }
        let mut commands = Vec::new();
        if slot.fetched.insert(channel) && !state.history_complete(channel) {
            slot.loading.insert(channel);
            commands.push(fetch_older(server, channel, state));
        }
        if self.reads_now(server, channel, states) {
            commands.extend(mark_read(server, channel, state));
        }
        commands
    }

    /// Previous history page of the displayed channel (F32).
    pub(super) fn load_older(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        // During a jump, the awaited page is that of the jump (F214).
        let jumping = self.thread.awaiting().is_some();
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        let busy = jumping || slot.loading.contains(&channel) || state.history_complete(channel);
        if busy || !slot.is_online() {
            return Vec::new();
        }
        slot.loading.insert(channel);
        slot.fetched.insert(channel);
        vec![fetch_older(server, channel, state)]
    }

    pub(super) fn send_draft(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let connected = self.slot(server).is_some_and(Slot::is_online);
        if !connected || states.state(server).is_none() {
            self.notice = Some(Translated::new(|lang| ChatText::NotConnected.text(lang)));
            return Vec::new();
        }
        if let Some(commands) = self
            .send_files((server, channel), states)
            .or_else(|| self.send_edit_with_files(server))
        {
            return commands;
        }
        let (message, purpose) = match self.composer.take(&mut self.revisions) {
            None => return Vec::new(),
            Some(Outgoing::New(body)) => (
                ClientMessage::SendMessage {
                    channel_id: channel,
                    content: OutgoingContent::text(body.clone()),
                    reply_to: None,
                },
                Purpose::Send(channel, body),
            ),
            Some(Outgoing::Reply(body, target)) => (
                ClientMessage::SendMessage {
                    channel_id: channel,
                    content: OutgoingContent::text(body.clone()),
                    reply_to: Some(target.message),
                },
                Purpose::Reply(SentReply {
                    body,
                    channel,
                    target,
                }),
            ),
            Some(Outgoing::Edit(message_id, body)) => (
                ClientMessage::EditMessage {
                    message_id,
                    body: Some(body),
                    remove_attachments: FileIds::default(),
                },
                Purpose::Edit,
            ),
        };
        let sending = matches!(purpose, Purpose::Send(..) | Purpose::Reply(_));
        let mut commands = vec![Command::Request {
            server,
            message,
            purpose,
        }];
        // Sending a message brings back to the bottom of the thread (F214); the server
        // processes the send before the latest messages page, which
        // therefore contains it.
        if sending {
            commands.extend(self.return_to_latest(server, channel, states));
        }
        commands
    }

    /// Edit one of one's messages of the displayed channel (F33).
    pub(super) fn start_edit(&mut self, id: MessageId, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let own = state
            .messages(channel)
            .into_iter()
            .find(|message| message.id == id && message.author_id == state.user_id());
        if let Some(message) = own {
            // From the displayed text, current nicknames included (F281).
            let content = &message.content;
            let text = state.shown_text(content.body_text(), content.mention_spans());
            self.composer.start_edit(id, &text, &mut self.revisions);
            self.edit_files_start(id, message.content.attachments());
        }
        Vec::new()
    }

    /// Delete a message of the displayed channel: one's own, or any
    /// for an admin (F33, F34).
    pub(super) fn delete_message(
        &mut self,
        id: MessageId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let allowed = state.messages(channel).into_iter().any(|message| {
            message.id == id
                && (message.author_id == state.user_id() || state.authority(channel).moderates())
        });
        if !allowed {
            return Vec::new();
        }
        vec![Command::Request {
            server,
            message: ClientMessage::DeleteMessage { message_id: id },
            purpose: Purpose::Delete,
        }]
    }

    /// Keeps the parsed text of the loaded messages of the displayed channel (F190
    /// to F194, F200): called before each published screen, it only parses
    /// the new or edited messages, or all of them if the displayed channel or
    /// its formatting setting changed (F199, live toggle). The
    /// excerpts of the open pinned list follow (F218).
    pub(crate) fn sync_bodies(&mut self, states: &dyn ServerStates) {
        self.sync_pin_excerpts(states);
        self.sync_search_excerpts(states);
        self.sync_direct_excerpts(states);
        let Some((server, channel)) = self.current() else {
            return;
        };
        let Some(state) = states.state(server) else {
            return;
        };
        let Some(formatting) = state.place(channel).map(PlaceInfo::formatting) else {
            return;
        };
        let messages = state.messages(channel);
        self.bodies
            .sync((server, channel, formatting), messages.iter().copied());
        self.bodies.quotes.sync(
            formatting,
            messages
                .iter()
                .filter_map(|message| super::replies::cited(message))
                .map(|(id, content)| (id, marked(content.body_text(), content.mention_spans()))),
        );
    }

    /// Toolbar button or composer shortcut,
    /// while writing as while editing a message
    /// (F195, F196); no effect in a channel without formatting (F200).
    pub(super) fn format(
        &mut self,
        button: FormatButton,
        selection: Range<usize>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.current_formatting(states) == Some(ChannelFormatting::Enabled) {
            self.composer.format(button, selection, &mut self.revisions);
        }
        Vec::new()
    }

    /// Formatting setting of the displayed channel (F199).
    pub(super) fn current_formatting(
        &self,
        states: &dyn ServerStates,
    ) -> Option<ChannelFormatting> {
        let (server, channel) = self.current()?;
        let state = states.state(server)?;
        state.place(channel).map(PlaceInfo::formatting)
    }

    /// Reveals a spoiler of a message of the displayed channel (F193).
    pub(super) fn reveal_spoiler(
        &mut self,
        id: MessageId,
        spoiler: usize,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.sync_bodies(states);
        self.bodies.reveal(id, spoiler);
        Vec::new()
    }

    /// History page not received: it can be requested again.
    fn history_failed(&mut self, server: ServerId, channel: ChannelId) {
        if let Some(slot) = self.slot_mut(server) {
            slot.loading.remove(&channel);
            slot.fetched.remove(&channel);
        }
    }

    /// A request failed: explained, and the draft of an unsent message given back.
    pub(crate) fn request_failed(
        &mut self,
        server: ServerId,
        purpose: Purpose,
        error: &RequestError,
    ) {
        let failed: fn(String) -> ChatText = match purpose {
            // Share: passed through `request_answered`; the others only announce.
            quiet @ (Purpose::Share(_)
            | Purpose::Speaking
            | Purpose::PrioritySpeaker
            | Purpose::Typing) => {
                tracing::debug!("request not acknowledged ({quiet:?}): {error}");
                return;
            }
            // Passed through their own handlers (`jump_refused`…).
            Purpose::Jump(..)
            | Purpose::Pin(_)
            | Purpose::Pins(..)
            | Purpose::Search(_)
            | Purpose::Gif(_)
            | Purpose::Profile(_)
            | Purpose::Choice(_)
            | Purpose::ServerPhoto(_)
            | Purpose::PreviewSettings(_)
            | Purpose::VideoLimits
            | Purpose::ServerTheme(_)
            | Purpose::Reply(_) => return,
            Purpose::Admin(action) => return self.admin_failed(server, action, error),
            Purpose::Storage(action) => return self.storage_failed(server, action, error),
            Purpose::Token => return self.token_failed(error),
            Purpose::Nickname => return self.nickname_failed(error),
            Purpose::HideConversation => return self.direct_failed(error),
            Purpose::Group => return self.group_failed(error),
            Purpose::Card(why) => return self.card_failed(server, why, error),
            Purpose::React => return self.reaction_failed(error),
            Purpose::Reactors(message, emoji) => {
                tracing::debug!("who reacted: request refused: {error}");
                return self.reactors_failed(server, message, emoji);
            }
            Purpose::Send(channel, body) => {
                return self.send_failed((server, channel), &body, error);
            }
            Purpose::Edit => ChatText::EditFailed,
            files @ (Purpose::RemoveFiles { .. }
            | Purpose::ChannelFiles
            | Purpose::SendFiles(_)
            | Purpose::CancelUpload) => return self.files_request_failed(&files, error),
            Purpose::Delete => ChatText::DeleteFailed,
            Purpose::RemovePreview => ChatText::RemovePreviewFailed,
            Purpose::History(channel) => {
                self.history_failed(server, channel);
                ChatText::HistoryFailed
            }
        };
        self.chat_failed(failed, error);
    }

    /// The banner of a failed request of the chat.
    pub(super) fn chat_failed(&mut self, failed: fn(String) -> ChatText, error: &RequestError) {
        let zone = self.zone;
        self.notice = Some(Translated::new(|lang| {
            failed(ConnectionText::Request(error.clone(), zone).text(lang)).text(lang)
        }));
    }
}

/// Requests the history page prior to the oldest loaded message,
/// or the latest messages if there are none (F32).
fn fetch_older(server: ServerId, channel: ChannelId, state: &ServerState) -> Command {
    let anchor = HistoryAnchor::older_than(state.oldest_loaded(channel));
    fetch(server, channel, anchor)
}

/// Marks the channel read up to the last loaded message, if it has unreads.
pub(super) fn mark_read(
    server: ServerId,
    channel: ChannelId,
    state: &ServerState,
) -> Option<Command> {
    if state.unread(channel) == 0 {
        return None;
    }
    let last = state.messages(channel).last()?.id;
    Some(Command::MarkRead {
        server,
        channel,
        message: last,
    })
}
