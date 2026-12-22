//! Nickname, model side (F278 to F283). The server owns the nickname: the
//! entry of the server in the list keeps the one `welcome` gives, then my
//! own `nickname_changed`, and a line says so once when `welcome` differs
//! from the kept one (renamed while offline). `set_nickname` is sent from
//! here; the banner and the sound of `profile_moderated` come from
//! `alerts/profile.rs`, the renamed messages from the server state.

use disvoice_protocol::{
    ClientMessage, ErrorCode, Nickname, ProfileEvent, ProfileRequest, ServerMessage, UserId,
};

use super::super::command::{Command, Purpose};
use super::super::intent::{AdminTab, ProfileIntent};
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::storage::read as read_storage;
use super::{AppModel, Slot};
use crate::i18n::{ConnectionText, ProfileText, ServersLabel, Translated};
use crate::servers::{RequestError, ServerEvent, ServerEventKind, ServerId};

impl AppModel {
    /// Actions on the profile.
    pub(super) fn profile_intent(
        &mut self,
        action: ProfileIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            ProfileIntent::SetNickname {
                server,
                user,
                nickname,
            } => self.set_nickname(server, user, &nickname, states),
            ProfileIntent::DismissNicknameNote(server) => {
                self.nickname_notes.retain(|(at, _)| *at != server);
                Vec::new()
            }
            ProfileIntent::ToggleStatusMenu => {
                self.presence.menu = !self.presence.menu;
                Vec::new()
            }
            ProfileIntent::ChooseStatus(status) => {
                self.choose_status(status);
                Vec::new()
            }
            page @ (ProfileIntent::RetryProfile
            | ProfileIntent::ToggleRefuseDirect
            | ProfileIntent::ChooseServer(_)
            | ProfileIntent::SaveNickname
            | ProfileIntent::SaveTagline
            | ProfileIntent::ChooseSite(_)
            | ProfileIntent::AddLink
            | ProfileIntent::RemoveLink(_)
            | ProfileIntent::PhotoChosen(_)
            | ProfileIntent::SavePhoto
            | ProfileIntent::CancelPhoto
            | ProfileIntent::RemovePhoto
            | ProfileIntent::ConfirmRemovePhoto
            | ProfileIntent::CancelRemovePhoto
            | ProfileIntent::ToggleAutoAway
            | ProfileIntent::SetAwayDelay(_)) => self.profile_page_intent(page, states),
        }
    }

    /// `set_nickname` on a connected server; a nickname that cannot be
    /// one is said in the banner without leaving.
    fn set_nickname(
        &mut self,
        server: ServerId,
        user: UserId,
        typed: &str,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let online = self.slot(server).is_some_and(Slot::is_online);
        if !online || states.state(server).is_none() {
            return Vec::new();
        }
        let Ok(nickname) = Nickname::new(typed.trim()) else {
            self.notice = Some(Translated::new(|lang| {
                let reason = ServersLabel::NicknameInvalid.text(lang).to_owned();
                ProfileText::NicknameFailed(reason).text(lang)
            }));
            return Vec::new();
        };
        vec![Command::Request {
            server,
            message: ClientMessage::Profile(ProfileRequest::SetNickname {
                user_id: user,
                nickname,
            }),
            purpose: Purpose::Nickname,
        }]
    }

    /// `set_nickname` refused: said in the banner (F278).
    pub(super) fn nickname_failed(&mut self, error: &RequestError) {
        let zone = self.zone;
        let error = error.clone();
        self.notice = Some(Translated::new(move |lang| match &error {
            RequestError::Rejected(ErrorCode::NicknameTaken) => {
                ProfileText::NicknameTaken.text(lang)
            }
            other => {
                let reason = ConnectionText::Request(other.clone(), zone).text(lang);
                ProfileText::NicknameFailed(reason).text(lang)
            }
        }))
    }

    /// Server event, after the rest of the model (the state already
    /// follows it): the kept nickname follows the server's.
    pub(super) fn nickname_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let mut commands = match &event.kind {
            ServerEventKind::Synchronized => self.nickname_welcomed(event.server, states),
            ServerEventKind::Message(message) => match profile_of(message) {
                Some(profile) => self.profile_message(event.server, profile, states),
                None => Vec::new(),
            },
            ServerEventKind::Status(_) | ServerEventKind::Voice(_) => Vec::new(),
        };
        commands.extend(self.profile_page_event(event, states));
        commands
    }

    /// Connected: the nickname of `welcome` replaces the kept one, with a
    /// line once if they differ (F279, F283).
    fn nickname_welcomed(&mut self, server: ServerId, states: &dyn ServerStates) -> Vec<Command> {
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let Some(save) = self.keep_nickname(server, state.nickname()) else {
            return Vec::new();
        };
        let (name, nickname) = (state.name().to_string(), state.nickname().to_string());
        let note = Translated::new(move |lang| {
            let (server, nickname) = (name.clone(), nickname.clone());
            ProfileText::NicknameNow { server, nickname }.text(lang)
        });
        self.nickname_notes.retain(|(at, _)| *at != server);
        self.nickname_notes.push((server, note));
        vec![save]
    }

    /// Profile event: my rename is kept in the entry of the server and
    /// closes its line; the open "who reacted" tooltip and the "Storage"
    /// tab read again after a rename. The other events are followed by T106 to T114.
    fn profile_message(
        &mut self,
        server: ServerId,
        event: &ProfileEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match event {
            ProfileEvent::NicknameChanged { user_id, nickname } => {
                let mine = states
                    .state(server)
                    .is_some_and(|state| state.user_id() == *user_id);
                if mine {
                    // A line about an older nickname would now be wrong.
                    self.nickname_notes.retain(|(at, _)| *at != server);
                }
                let mut commands: Vec<Command> = mine
                    .then(|| self.keep_nickname(server, nickname))
                    .flatten()
                    .into_iter()
                    .collect();
                commands.extend(self.reactors_renamed(server));
                commands.extend(self.storage_renamed(server));
                commands
            }
            ProfileEvent::StatusChanged { .. }
            | ProfileEvent::ProfileChanged { .. }
            | ProfileEvent::ProfileModerated { .. }
            | ProfileEvent::AvatarChanged { .. }
            | ProfileEvent::Profile { .. }
            | ProfileEvent::ProfileFeaturesChanged { .. }
            | ProfileEvent::MemberCountChanged { .. } => Vec::new(),
        }
    }

    /// Keeps the server's nickname in the entry of the server, the only
    /// place the client writes it; `None` if it is already the kept one.
    fn keep_nickname(&mut self, server: ServerId, nickname: &Nickname) -> Option<Command> {
        let slot = self.slot_mut(server)?;
        if slot.saved.nickname == *nickname {
            return None;
        }
        slot.saved.nickname.clone_from(nickname);
        let saved = slot.saved.clone();
        self.saved.add(saved);
        Some(Command::SaveServers(self.saved.clone()))
    }

    /// The "Storage" tab of this server's admin menu reads its figures
    /// again: its largest files carry the nickname of their author without
    /// their identity (F280). An error shown stays.
    fn storage_renamed(&mut self, server: ServerId) -> Vec<Command> {
        match &mut self.panel {
            Some(Panel::Admin(panel))
                if panel.server == server && panel.tab == AdminTab::Storage =>
            {
                read_storage(panel, &mut self.storage)
            }
            Some(_) | None => Vec::new(),
        }
    }

    /// The open "who reacted" tooltip of this server asks again: its
    /// nicknames, and a response still on its way, may predate the rename.
    fn reactors_renamed(&mut self, server: ServerId) -> Vec<Command> {
        let key = self.reacting.tip.as_ref().map(|tip| tip.key);
        match key {
            Some(key) if key.server == server => {
                self.reaction_moved(server, key.message, key.emoji, false)
            }
            Some(_) | None => Vec::new(),
        }
    }
}

/// The profile event a server message carries, if any: only a profile
/// event touches the nickname.
fn profile_of(message: &ServerMessage) -> Option<&ProfileEvent> {
    use ServerMessage as M;
    match message {
        M::Profile(profile) => Some(profile),
        M::Hello { .. } | M::Welcome { .. } | M::Ack { .. } | M::Error { .. } => None,
        M::Disconnected { .. } | M::UserConnected { .. } | M::UserDisconnected { .. } => None,
        M::RoleChanged { .. } | M::ServerRenamed { .. } | M::ServerAccessChanged { .. } => None,
        M::DefaultBitrateChanged { .. } | M::ShareBitrateChanged { .. } => None,
        M::ViewRefreshed { .. } | M::LayoutChanged { .. } | M::MessageCreated { .. } => None,
        M::MessageEdited { .. } | M::MessageDeleted { .. } | M::History { .. } => None,
        M::HistoryReset { .. } | M::ReactionChanged { .. } | M::ReactionCleared { .. } => None,
        M::Reactors { .. } | M::MessagePinned { .. } | M::MessageUnpinned { .. } => None,
        M::Pins { .. } | M::SearchResults { .. } | M::VoiceJoined { .. } => None,
        M::VoiceLeft { .. } | M::VoiceMoved { .. } | M::SelfVoiceChanged { .. } => None,
        M::ServerMuteChanged { .. } | M::SpeakingChanged { .. } | M::ShareStarted { .. } => None,
        M::ShareStopped { .. } | M::SdpOffer { .. } | M::SdpAnswer { .. } => None,
        M::IceCandidate { .. } | M::VoiceTrack { .. } | M::Config { .. } => None,
        M::ConfigPlan { .. } | M::ConfigApplied { .. } | M::UploadReady { .. } => None,
        M::Gifs { .. } | M::FileLimitsChanged { .. } | M::GifLibraryChanged { .. } => None,
        M::Storage { .. } | M::CleanupPlan { .. } | M::CleanupApplied { .. } => None,
        M::StorageAlert { .. } | M::Direct(_) | M::LinkPreview(_) | M::Priority(_) => None,
    }
}
