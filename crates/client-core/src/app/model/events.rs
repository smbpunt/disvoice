//! Server events: connection state, synchronization and
//! real-time messages (F35).

use disvoice_protocol::{MessageId, Role, ServerMessage, UserId};

use super::super::command::Command;
use super::super::states::ServerStates;
use super::alerts::{Alert, Known, alert, channel_info, moved_banner, stop_alert};
use super::chat::mark_read;
use super::{AppModel, Slot};
use crate::i18n::{AlertText, ChatText, Translated};
use crate::servers::{ConnectionStatus, ServerEvent, ServerEventKind, ServerId, StopReason};
use crate::state::ServerState;

impl AppModel {
    /// Applies a server event, already applied to its state by the
    /// manager.
    pub(crate) fn handle_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let shown = self.current();
        self.storage_event(event);
        let mut commands = self.apply_event(event, states);
        commands.extend(self.follow_voice(states));
        self.remember_room(states);
        self.shown_changed(shown);
        commands.extend(self.settle_thread(states));
        self.settle_message_menu(states);
        self.settle_removal(states);
        commands.extend(self.pins_event(event, states));
        commands.extend(self.search_event(event, states));
        commands.extend(self.nickname_event(event, states));
        commands.extend(self.card_event(event, states));
        commands.extend(self.end_rename_out_of_focus());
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
        if let Some(state) = states.state(server) {
            self.alerts.roles.insert(server, state.role());
        }
        let mut commands = self.conversations_synchronized(server);
        commands.extend(self.drop_gone_channel_levels(server, states));
        self.ensure_channel(server, states);
        if self.selected() == Some(server) {
            commands.extend(self.refresh_current(states));
        }
        commands
    }

    fn server_message(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match message {
            ServerMessage::History { channel_id, .. } => {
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
            ServerMessage::RoleChanged { user_id, role } => {
                self.role_changed(server, *user_id, *role, states);
                Vec::new()
            }
            ServerMessage::ShareStopped {
                user_id, reason, ..
            } => self.share_stopped(server, *user_id, *reason, states),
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
            | ServerMessage::DefaultBitrateChanged { .. }
            | ServerMessage::MessageEdited { .. }
            | ServerMessage::SpeakingChanged { .. }
            // Sounds and banner: `message_alert` (profile: `nickname_event` too).
            | ServerMessage::VoiceJoined { .. }
            | ServerMessage::VoiceLeft { .. }
            | ServerMessage::VoiceMoved { .. }
            | ServerMessage::ServerMuteChanged { .. }
            // Followed by the server state, shown by the participants'
            // icons (F140).
            | ServerMessage::SelfVoiceChanged { .. }
            | ServerMessage::SdpOffer { .. }
            | ServerMessage::SdpAnswer { .. }
            | ServerMessage::IceCandidate { .. }
            | ServerMessage::VoiceTrack { .. }
            | ServerMessage::Config { .. }
            | ServerMessage::ConfigPlan { .. }
            | ServerMessage::ConfigApplied { .. }
            // Protocol 6 (files, GIFs, storage): not followed yet.
            | ServerMessage::UploadReady { .. }
            | ServerMessage::Gifs { .. }
            | ServerMessage::FileLimitsChanged { .. }
            | ServerMessage::GifLibraryChanged { .. }
            | ServerMessage::Storage { .. }
            | ServerMessage::CleanupPlan { .. }
            | ServerMessage::CleanupApplied { .. }
            | ServerMessage::StorageAlert { .. }
            // Followed by the server state; the share chain reads the
            // ceiling itself.
            | ServerMessage::ShareStarted { .. }
            | ServerMessage::ShareBitrateChanged { .. } => Vec::new(),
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
            // Recherche (T69) : suivie par `search_event`.
            ServerMessage::SearchResults { .. } => Vec::new(),
            ServerMessage::HistoryReset { channel_id } => self.history_reset(server, *channel_id),
            ServerMessage::Profile(event) => self.profile_photo_event(server, event),
            // Protocol 9 (direct messages): `direct.rs`.
            ServerMessage::Direct(_) => self.conversation_event(server, message, states),
            // Followed by the server state; banner of the previews: `alerts`.
            ServerMessage::LinkPreview(_) | ServerMessage::Priority(_) => Vec::new(),
        }
    }

    /// The message being edited was deleted.
    fn message_deleted(&mut self, server: ServerId, message: MessageId) {
        if self.selected() == Some(server)
            && self.composer.editing() == Some(message)
            && self.composer.cancel_edit(&mut self.revisions)
        {
            self.notice = Some(Translated::new(|lang| {
                ChatText::EditedMessageDeleted.text(lang)
            }));
        }
    }

    /// New layout: the displayed channel may have disappeared.
    pub(super) fn layout_changed(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.ensure_channel(server, states);
        self.forget_deleted_files(server, states);
        if self.selected() == Some(server) {
            self.refresh_current(states)
        } else {
            Vec::new()
        }
    }

    /// A role changes: ours makes the administration menu appear or
    /// disappear.
    fn role_changed(
        &mut self,
        server: ServerId,
        user: UserId,
        role: Role,
        states: &dyn ServerStates,
    ) {
        let me = states.state(server).map(ServerState::user_id);
        if me == Some(user) {
            self.own_role_changed(server, role);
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

/// Sounds and banner of the events (F134 to F138): the rule is in
/// `alerts`, here what it reads and what it changes.
impl AppModel {
    /// Sound and banner of a message, from what I know.
    fn message_alert(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let memory = &self.alerts;
        let known = Known {
            state,
            my_channel: states
                .active_voice()
                .filter(|(active, _)| *active == server)
                .map(|(_, channel)| channel),
            last_room: memory
                .room
                .as_ref()
                .filter(|(at, ..)| *at == server)
                .map(|(_, channel, name)| (*channel, name.as_str())),
            redeeming: memory.redeeming == Some(server),
            previous_role: memory.roles.get(&server).copied(),
        };
        let mut found = alert(message, &known);
        self.alerts.roles.insert(server, state.role());
        self.follow_alert(server, message, state, &mut found);
        self.raise(found)
    }

    /// What the model keeps of a message for what follows: the token has had
    /// its answer; the name of a channel where I was moved, still unknown,
    /// arrives with the refreshed view.
    fn follow_alert(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        state: &ServerState,
        found: &mut Alert,
    ) {
        if let ServerMessage::RoleChanged { user_id, .. } = message
            && *user_id == state.user_id()
        {
            self.alerts.redeeming = None;
        }
        if let ServerMessage::VoiceMoved { channel_id } = message {
            self.alerts.pending_move = found.banner.is_none().then_some((server, *channel_id));
        }
        if matches!(
            message,
            ServerMessage::ViewRefreshed { .. } | ServerMessage::LayoutChanged { .. }
        ) && let Some(banner) = self.pending_move_banner(server, state)
        {
            found.banner = Some(banner);
        }
    }

    /// Pending "moved" banner, if the channel is now known.
    fn pending_move_banner(&mut self, server: ServerId, state: &ServerState) -> Option<AlertText> {
        let (at, channel) = self.alerts.pending_move?;
        let banner = channel_info(state, channel)
            .filter(|_| at == server)
            .map(|info| moved_banner(&state.name().to_string(), &info.name.to_string()))?;
        self.alerts.pending_move = None;
        Some(banner)
    }

    /// End of session announced: kicked or banned (F134, F135).
    fn stopped_alert(
        &mut self,
        server: ServerId,
        reason: &StopReason,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let name = match (states.state(server), self.slot(server)) {
            (Some(state), _) => state.name().to_string(),
            (None, Some(slot)) => slot.saved.address.to_string(),
            (None, None) => return Vec::new(),
        };
        let found = stop_alert(&name, reason, self.zone);
        self.raise(found)
    }

    /// Displays the banner (it replaces the previous one) and returns the sound, if it
    /// is to be played.
    fn raise(&mut self, found: Alert) -> Vec<Command> {
        if let Some(banner) = found.banner {
            self.notice = Some(Translated::new(|lang| banner.text(lang)));
        }
        found
            .cue
            .and_then(|kind| self.cue_command(kind))
            .into_iter()
            .collect()
    }

    /// Keeps the name of my voice channel: a channel made reserved disappears
    /// from the state before I leave it (F134). A pending "moved" banner
    /// on a server where I am no longer in voice is forgotten.
    pub(super) fn remember_room(&mut self, states: &dyn ServerStates) {
        let active = states.active_voice();
        if let Some((at, _)) = self.alerts.pending_move
            && active.map(|(server, _)| server) != Some(at)
        {
            self.alerts.pending_move = None;
        }
        let Some((server, channel)) = active else {
            return;
        };
        let name = states
            .state(server)
            .and_then(|state| channel_info(state, channel))
            .map(|info| info.name.to_string());
        if let Some(name) = name {
            self.alerts.room = Some((server, channel, name));
        }
    }
}
