//! Server events that touch the pinned messages (F218, F219): the
//! open list follows pins, unpins, deletions and
//! edits, and it is requested again when what the reader can read
//! changes (reconnection, refreshed view, channel history setting).
//! Without any pinned message left, it closes.
//! A page that is no longer awaited, for another channel or a closed
//! list, is ignored.

use disvoice_protocol::{ChannelId, ChatMessage, MessageId, ServerMessage};

use super::super::super::command::Command;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use crate::servers::{ServerEvent, ServerEventKind, ServerId};
use crate::state::{Pinned, WindowPlace};

impl AppModel {
    /// Server event, after the rest of the model (the thread already follows
    /// the displayed chat). A lost connection will not get the pages it
    /// was awaiting; synchronized, it requests the open list again.
    pub(in super::super) fn pins_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let server = event.server;
        self.close_without_pins(states);
        match &event.kind {
            // `Connected` follows synchronization: the list requested again
            // then is on its way, it is not forgotten.
            ServerEventKind::Status(status) => {
                if status.without_session() {
                    self.side.pins.requests.remove(&server);
                }
                Vec::new()
            }
            ServerEventKind::Synchronized => {
                self.side.pins.requests.remove(&server);
                self.reload_pins(server, states)
            }
            ServerEventKind::Message(message) => self.pin_message(server, message, states),
            ServerEventKind::Voice(_) => Vec::new(),
        }
    }

    /// Server message: each message that touches the pinned messages has its
    /// function; the others do not touch them.
    fn pin_message(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        use ServerMessage as M;
        match message {
            M::MessagePinned {
                channel_id: c,
                message_id: m,
            } => self.message_pinned(server, *c, *m, states),
            M::MessageUnpinned {
                channel_id: c,
                message_id: m,
            } => self.unpinned(server, *c, *m),
            M::MessageDeleted {
                channel_id: c,
                message_id: m,
            } => self.deleted(server, *c, *m),
            M::MessageEdited { message } => self.edited(server, message),
            M::Pins {
                channel_id,
                messages,
                state,
            } => self.page_arrived(server, *channel_id, (messages, *state)),
            // A reset (many messages or files removed) reloads it too.
            M::ViewRefreshed { .. } | M::HistoryReset { .. } => self.reload_pins(server, states),
            M::LayoutChanged { .. } => self.history_mode_changed(server, states),
            M::Hello { .. } | M::Welcome { .. } | M::Ack { .. } | M::Error { .. } => Vec::new(),
            M::Disconnected { .. } | M::UserConnected { .. } => Vec::new(),
            M::UserDisconnected { .. } | M::Roles(_) => Vec::new(),
            M::ServerRenamed { .. } | M::ServerAccessChanged { .. } => Vec::new(),
            M::Settings(_) | M::VoiceJoined { .. } => Vec::new(),
            M::VoiceLeft { .. }
            | M::SelfVoiceChanged { .. }
            | M::SpeechRightChanged { .. }
            | M::SdpOffer { .. } => Vec::new(),
            M::SdpAnswer { .. } | M::IceCandidate { .. } | M::VoiceTrack { .. } => Vec::new(),
            M::SpeakingChanged { .. } | M::ServerMuteChanged { .. } => Vec::new(),
            M::VoiceMoved { .. } | M::ShareStarted { .. } | M::ShareStopped { .. } => Vec::new(),
            M::Video(_) | M::History { .. } | M::Reactors { .. } => Vec::new(),
            M::ReactionChanged { .. } | M::ReactionCleared { .. } => Vec::new(),
            M::SearchResults { .. } | M::Config(_) => Vec::new(),
            // Protocol 6 (files, GIFs, storage): not followed yet.
            M::UploadReady { .. } | M::Gifs { .. } | M::FileLimitsChanged { .. } => Vec::new(),
            M::GifLibraryChanged { .. } | M::Storage { .. } | M::CleanupPlan { .. } => Vec::new(),
            M::CleanupApplied { .. } | M::StorageAlert { .. } => Vec::new(),
            // Protocol 8 (profile): a renamed author is shown with the
            // nickname the server state holds (`view/pins.rs`).
            M::Profile(_) => Vec::new(),
            // Protocol 9 (direct messages): not followed yet.
            M::Direct(_) => Vec::new(),
            // Protocol 10 (link previews): never shown in the pinned (F383).
            M::LinkPreview(_) => Vec::new(),
            // Protocol 11 (priority speaker): nothing to do with messages.
            M::Priority(_) => Vec::new(),
            // Protocol 13 (theme of the server): nothing to do with messages.
            M::Theme(_) => Vec::new(),
            // Protocol 14 (music and videos): nothing to do with messages.
            M::Playback(_) => Vec::new(),
            // Offline members and bans: no message in them.
            M::Members(_) => Vec::new(),
            // A new message is never pinned: it is afterwards,
            // through `message_pinned`.
            M::MessageCreated { .. } => Vec::new(),
        }
    }

    /// An admin pinned a message (F219). In the thread displayed at the
    /// latest messages, a line says so under the most recent; in the
    /// open list, it enters if it is loaded, otherwise the list is
    /// requested again, as when its first page has not yet arrived
    /// (it may have been read before it). Announced after its deletion
    /// (known protocol limit), it is ignored.
    fn message_pinned(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        id: MessageId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let place = (server, channel);
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        if self.side.pins.notices.is_gone(place, id) {
            return Vec::new();
        }
        let latest = state.window_place(channel) == WindowPlace::Latest;
        if self.thread.channel() == Some(place)
            && latest
            && let Some(last) = state.newest_loaded(channel)
        {
            self.side.pins.notices.pinned(place, last);
        }
        let known = state.loaded_message(channel, id);
        let outdated = self
            .pin_list(server, channel)
            .is_some_and(|list| !list.loaded() || list.pinned(id, known) == Pinned::Reload);
        if outdated {
            self.pins_outdated(server, channel)
        } else {
            Vec::new()
        }
    }

    /// Unpinned: it leaves the list; before its first page, it is
    /// requested again, and emptied while some remain, too.
    fn unpinned(&mut self, server: ServerId, channel: ChannelId, id: MessageId) -> Vec<Command> {
        let outdated = self.pin_list(server, channel).is_some_and(|list| {
            list.removed(id);
            !list.loaded()
        });
        if outdated {
            return self.pins_outdated(server, channel);
        }
        self.pins_settled(server, channel)
    }

    /// Deleted: it leaves the list, and a pin announced after is
    /// ignored in the displayed thread.
    fn deleted(&mut self, server: ServerId, channel: ChannelId, id: MessageId) -> Vec<Command> {
        if self.thread.channel() == Some((server, channel)) {
            self.side.pins.notices.deleted((server, channel), id);
        }
        if let Some(list) = self.pin_list(server, channel) {
            list.removed(id);
        }
        self.pins_settled(server, channel)
    }

    /// Edited: its excerpt follows; unpinned in the meantime, it leaves.
    fn edited(&mut self, server: ServerId, message: &ChatMessage) -> Vec<Command> {
        let channel = message.channel_id;
        if let Some(list) = self.pin_list(server, channel) {
            list.edited(message);
        }
        self.pins_settled(server, channel)
    }
}
