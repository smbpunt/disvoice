//! Server events: connection state, synchronization and
//! real-time messages (F35).

use disvoice_protocol::{History, MessageId, ServerMessage};

use super::super::command::Command;
use super::super::states::ServerStates;
use super::chat::mark_read;
use super::{AppModel, Slot};
use crate::i18n::ChatText;
use crate::servers::{ConnectionStatus, ServerEvent, ServerEventKind, ServerId};

impl AppModel {
    /// Applies a server event, already applied to its state by the
    /// manager.
    pub(crate) fn handle_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let (shown, hidden) = (self.current(), self.page_over_the_chat());
        self.storage_event(event);
        self.members_event(event, states);
        self.role_holders_event(event);
        self.see_as_event(event);
        self.scope_settings_event(event);
        let mut commands = self.apply_event(event, states);
        commands.extend(self.follow_voice(states));
        self.remember_room(states);
        self.shown_changed(shown);
        commands.extend(self.settle_admin_page(states));
        commands.extend(self.settle_thread(states));
        self.read_once_uncovered(hidden, &mut commands, states);
        self.settle_menus(states);
        self.settle_removal(states);
        self.settle_lost_rights(states);
        commands.extend(self.pins_event(event, states));
        commands.extend(self.search_event(event, states));
        commands.extend(self.nickname_event(event, states));
        commands.extend(self.card_event(event, states));
        commands.extend(self.settle_gestures(states));
        commands.extend(self.share_reconcile(states));
        commands.extend(self.photo_event(event, states));
        commands.extend(self.settle_photos(states));
        commands
    }

    fn apply_event(&mut self, event: &ServerEvent, states: &dyn ServerStates) -> Vec<Command> {
        let server = event.server;
        if self.form_server() == Some(server) {
            return self.form_event(server, &event.kind, states);
        }
        if self.slot(server).is_none() {
            return Vec::new();
        }
        match &event.kind {
            ServerEventKind::Status(status) => {
                // Only an open session is closed by an admin: a
                // ban read at connection is not an action (F134).
                let live = self.slot(server).is_some_and(Slot::is_online);
                self.status_changed(server, status);
                self.reacting.status_changed(server, status);
                match status {
                    ConnectionStatus::Stopped(reason) => {
                        self.voice_links.remove(&server);
                        self.alerts.drop_move(server);
                        if live {
                            self.stopped_alert(server, reason, states)
                        } else {
                            Vec::new()
                        }
                    }
                    ConnectionStatus::Reconnecting { .. } => {
                        self.alerts.drop_move(server);
                        Vec::new()
                    }
                    ConnectionStatus::Connecting | ConnectionStatus::Connected => Vec::new(),
                }
            }
            ServerEventKind::Synchronized => self.synchronized(server, states),
            ServerEventKind::Message(message) => {
                let mut commands = self.server_message(server, message, states);
                commands.extend(self.message_alert(server, message, states));
                commands
            }
            ServerEventKind::Voice(status) => self.voice_changed(server, status, states),
        }
    }

    /// Connection (or reconnection) established: the state has just been rebuilt,
    /// the history of the displayed channel is to be reloaded.
    fn synchronized(&mut self, server: ServerId, states: &dyn ServerStates) -> Vec<Command> {
        if let Some(slot) = self.slot_mut(server) {
            slot.status = ConnectionStatus::Connected;
            slot.fetched.clear();
            slot.loading.clear();
        }
        self.forget_thread(server);
        self.modals.forget(server);
        self.alerts.playback.forget(server);
        if let Some(state) = states.state(server) {
            self.alerts.roles.insert(server, state.role());
        }
        let mut commands = self.conversations_synchronized(server);
        commands.extend(self.drop_gone_channel_levels(server, states));
        self.ensure_channel(server, states);
        if self.selected() == Some(server) {
            commands.extend(self.refresh_current(states));
        }
        commands.extend(self.queue_after_cut(server, states));
        commands.extend(self.admin_page_after_cut(server, states));
        commands
    }

    fn server_message(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match message {
            ServerMessage::History(History { channel_id, .. }) => {
                self.history_arrived(server, *channel_id, states)
            }
            server_message @ ServerMessage::MessageCreated { message } => {
                let notice = self.message_received(server, message, states);
                let mut commands = self.mark_current_read(server, message.channel_id, states);
                commands.extend(notice);
                commands.extend(self.conversation_event(server, server_message, states));
                commands
            }
            ServerMessage::MessageDeleted { message_id, .. } => {
                self.message_deleted(server, *message_id);
                self.reacting.message_gone(server, *message_id);
                self.reply_target_deleted(server, *message_id);
                Vec::new()
            }
            ServerMessage::LayoutChanged { .. } => {
                let mut commands = self.layout_changed(server, states);
                commands.extend(self.drop_gone_channel_levels(server, states));
                commands
            }
            ServerMessage::ViewRefreshed { .. } => {
                let mut commands = self.view_refreshed(server, states);
                commands.extend(self.drop_gone_channel_levels(server, states));
                commands
            }
            ServerMessage::Roles(_) => {
                self.roles_changed(server, message, states);
                Vec::new()
            }
            ServerMessage::ShareStarted { share } => {
                self.video_changed(server, share.channel_id, share.user_id, states);
                Vec::new()
            }
            ServerMessage::ShareStopped {
                user_id,
                channel_id,
                reason,
            } => self.share_stopped(server, (*user_id, *channel_id), *reason, states),
            ServerMessage::Video(event) => self.video_event(server, event, states),
            ServerMessage::SpeechRightChanged { user_id, state, .. } => {
                self.speech_right_changed((server, *user_id), *state, states)
            }
            ServerMessage::Hello { .. }
            | ServerMessage::Welcome { .. }
            | ServerMessage::Ack { .. }
            | ServerMessage::Error { .. }
            | ServerMessage::Disconnected { .. }
            | ServerMessage::UserConnected { .. }
            // The card stays open, "Offline" (F309): `card_event`.
            | ServerMessage::UserDisconnected { .. }
            | ServerMessage::ServerRenamed { .. }
            | ServerMessage::ServerAccessChanged { .. }
            | ServerMessage::Settings(_)
            | ServerMessage::MessageEdited { .. }
            | ServerMessage::SpeakingChanged { .. }
            // Sounds and banner: `message_alert` (profile: `nickname_event` too).
            | ServerMessage::VoiceJoined { .. }
            | ServerMessage::VoiceLeft { .. }
            | ServerMessage::VoiceMoved { .. }
            | ServerMessage::ServerMuteChanged { .. }
            // Followed by the server state (F140).
            | ServerMessage::SelfVoiceChanged { .. }
            | ServerMessage::SdpOffer { .. }
            | ServerMessage::SdpAnswer { .. }
            | ServerMessage::IceCandidate { .. }
            | ServerMessage::VoiceTrack { .. }
            | ServerMessage::Config(_)
            | ServerMessage::UploadReady { .. }
            | ServerMessage::Gifs { .. }
            | ServerMessage::FileLimitsChanged { .. }
            | ServerMessage::GifLibraryChanged { .. }
            | ServerMessage::Storage { .. }
            | ServerMessage::CleanupPlan { .. }
            | ServerMessage::CleanupApplied { .. }
            | ServerMessage::StorageAlert { .. } => Vec::new(),
            // Reactions (T66): the "who reacted" tooltip follows.
            ServerMessage::ReactionChanged {
                message_id,
                emoji,
                count,
                ..
            } => self.reaction_moved(server, *message_id, *emoji, count.0 == 0),
            ServerMessage::ReactionCleared {
                message_id, emoji, ..
            } => self.reaction_moved(server, *message_id, *emoji, true),
            ServerMessage::Reactors {
                message_id,
                emoji,
                users,
                total,
            } => self.reactors_arrived(server, *message_id, *emoji, (users, *total)),
            // Pinned (T67): followed by `pins_event`.
            ServerMessage::MessagePinned { .. }
            | ServerMessage::MessageUnpinned { .. }
            | ServerMessage::Pins { .. } => Vec::new(),
            // Search (T69): followed by `search_event`.
            ServerMessage::SearchResults { .. } => Vec::new(),
            ServerMessage::HistoryReset { channel_id } => self.history_reset(server, *channel_id),
            ServerMessage::Profile(event) => self.profile_photo_event(server, event),
            // Protocol 9 (direct messages): `direct.rs`.
            ServerMessage::Direct(_) => self.conversation_event(server, message, states),
            // Followed by the server state; banner of the previews: `alerts`.
            ServerMessage::LinkPreview(_) | ServerMessage::Priority(_) => Vec::new(),
            // Followed by the server state, then by `settle_themes`.
            ServerMessage::Theme(_) => Vec::new(),
            // Followed by the server state too, then by `follow_playback`.
            ServerMessage::Playback(event) => {
                self.playback_told(server, event, states);
                Vec::new()
            }
            // Followed by `members_event` (F584).
            ServerMessage::Members(_) => Vec::new(),
        }
    }

    /// The message being edited was deleted.
    fn message_deleted(&mut self, server: ServerId, message: MessageId) {
        if self.selected() == Some(server)
            && self.composer.editing() == Some(message)
            && self.composer.cancel_edit(&mut self.revisions)
        {
            self.say(|_| ChatText::EditedMessageDeleted);
        }
    }

    /// New layout: the displayed channel may have disappeared, or its history
    /// setting changed (F55).
    pub(super) fn layout_changed(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.ensure_channel(server, states);
        self.forget_deleted_files(server, states);
        let mut commands = self.reload_dropped(server, states);
        if self.selected() == Some(server) {
            commands.extend(self.refresh_current(states));
        }
        commands
    }

    /// Roles change: mine make the administration menu appear or disappear.
    fn roles_changed(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        states: &dyn ServerStates,
    ) {
        let state = states.state(server);
        if state.is_some_and(|state| state.tells_my_roles(message)) {
            self.own_role_changed(server, states);
        }
    }

    /// The displayed channel receives messages: they are read (F35), except
    /// behind the call view (F181) or out of the foreground (F324), and only
    /// with the thread at the bottom on the latest messages (F214).
    pub(super) fn mark_current_read(
        &self,
        server: ServerId,
        channel: disvoice_protocol::ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match states.state(server) {
            Some(state) if self.reads_now(server, channel, states) => {
                mark_read(server, channel, state).into_iter().collect()
            }
            Some(_) | None => Vec::new(),
        }
    }
}
