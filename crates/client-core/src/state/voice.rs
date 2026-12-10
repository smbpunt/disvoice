//! Voice presence of a server: who is in which channel (F12), who
//! is speaking (F25), who is muted by an admin (F109) and the
//! microphone/headset state chosen by each one (F140). Pure logic, kept by
//! [`super::ServerState`] which already holds the channels.

use std::collections::{HashMap, HashSet};

use disvoice_protocol::{
    ChannelId, ChannelInfo, SelfVoice, ServerMute, SpeakingState, UserId, VoiceState,
};

/// Voice channel of each user, current speakers, muted microphones
/// and microphone/headset state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct VoicePresence {
    channels: HashMap<UserId, ChannelId>,
    speaking: HashSet<UserId>,
    muted: HashSet<UserId>,
    /// Microphone/headset state of those present; forgotten on leaving voice.
    self_voice: HashMap<UserId, SelfVoice>,
}

impl VoicePresence {
    /// Initial presence, from `welcome`.
    pub(crate) fn new(states: &[VoiceState]) -> Self {
        Self {
            channels: states
                .iter()
                .map(|state| (state.user_id, state.channel_id))
                .collect(),
            speaking: HashSet::new(),
            muted: states
                .iter()
                .filter(|state| state.server_mute == ServerMute::Muted)
                .map(|state| state.user_id)
                .collect(),
            self_voice: states
                .iter()
                .map(|state| (state.user_id, state.self_voice))
                .collect(),
        }
    }

    /// `voice_joined`: one does not speak on arrival.
    pub(crate) fn joined(
        &mut self,
        user: UserId,
        channel: ChannelId,
        mute: ServerMute,
        self_voice: SelfVoice,
    ) {
        self.channels.insert(user, channel);
        self.speaking.remove(&user);
        self.self_voice.insert(user, self_voice);
        self.mute_changed(user, mute);
    }

    /// `self_voice_changed`: ignored for a user outside voice.
    pub(crate) fn self_voice_changed(&mut self, user: UserId, state: SelfVoice) {
        if self.channels.contains_key(&user) {
            self.self_voice.insert(user, state);
        }
    }

    /// Microphone/headset state of this user, if they are in voice.
    pub(crate) fn self_voice(&self, user: UserId) -> Option<SelfVoice> {
        self.self_voice.get(&user).copied()
    }

    /// `server_mute_changed`: muted, one no longer speaks.
    pub(crate) fn mute_changed(&mut self, user: UserId, mute: ServerMute) {
        match mute {
            ServerMute::Muted => {
                self.muted.insert(user);
                self.speaking.remove(&user);
            }
            ServerMute::Unmuted => {
                self.muted.remove(&user);
            }
        }
    }

    /// Is this user's microphone muted by an admin?
    pub(crate) fn is_muted(&self, user: UserId) -> bool {
        self.muted.contains(&user)
    }

    /// `voice_left` or disconnection.
    pub(crate) fn left(&mut self, user: UserId) {
        self.channels.remove(&user);
        self.speaking.remove(&user);
        self.self_voice.remove(&user);
    }

    /// `speaking_changed`.
    pub(crate) fn speaking_changed(&mut self, user: UserId, state: SpeakingState) {
        match state {
            SpeakingState::Speaking => self.speaking.insert(user),
            SpeakingState::Silent => self.speaking.remove(&user),
        };
    }

    /// New layout: the presence in a deleted channel disappears.
    pub(crate) fn layout_changed(&mut self, channels: &[ChannelInfo]) {
        let known: HashSet<ChannelId> = channels.iter().map(|channel| channel.id).collect();
        self.channels.retain(|_, channel| known.contains(channel));
        let present = &self.channels;
        self.speaking.retain(|user| present.contains_key(user));
        self.self_voice.retain(|user, _| present.contains_key(user));
    }

    /// Voice channel of a user.
    pub(crate) fn channel_of(&self, user: UserId) -> Option<ChannelId> {
        self.channels.get(&user).copied()
    }

    /// Participants of a channel, by increasing identifier.
    pub(crate) fn participants(&self, channel: ChannelId) -> Vec<UserId> {
        let mut users: Vec<UserId> = self
            .channels
            .iter()
            .filter(|(_, current)| **current == channel)
            .map(|(user, _)| *user)
            .collect();
        users.sort();
        users
    }

    /// Cet utilisateur parle-t-il ?
    pub(crate) fn is_speaking(&self, user: UserId) -> bool {
        self.speaking.contains(&user)
    }
}
