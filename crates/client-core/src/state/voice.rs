//! Voice presence of a server: who is in which channel (F12), who
//! is speaking in my channel (F25, F171), with priority or not (F440), who
//! is muted by an admin (F109) and the microphone/headset state chosen by
//! each one (F140). Pure logic, kept by [`super::ServerState`] which
//! already holds the channels.

use std::collections::{HashMap, HashSet};

use disvoice_protocol::{
    ChannelId, ChannelInfo, PriorityState, SelfVoice, ServerMute, SpeakingState, UserId, VoiceState,
};

/// Voice channel of each user, current and priority speakers, muted
/// microphones and microphone/headset state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VoicePresence {
    me: UserId,
    channels: HashMap<UserId, ChannelId>,
    /// Those who speak in my voice channel (F171): the server tells only
    /// those present there, so nothing is known outside it.
    speaking: HashSet<UserId>,
    /// Priority speakers of my voice channel, told in the same way.
    priority: HashSet<UserId>,
    muted: HashSet<UserId>,
    /// Microphone/headset state of those present; forgotten on leaving voice.
    self_voice: HashMap<UserId, SelfVoice>,
}

impl VoicePresence {
    /// Initial presence, from `welcome`.
    pub(crate) fn new(me: UserId, states: &[VoiceState]) -> Self {
        Self {
            me,
            channels: states
                .iter()
                .map(|state| (state.user_id, state.channel_id))
                .collect(),
            speaking: HashSet::new(),
            priority: HashSet::new(),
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

    /// `voice_joined`: one does not speak on arrival. When I arrive, the
    /// server then tells who speaks in the channel, with priority or not.
    pub(crate) fn joined(
        &mut self,
        user: UserId,
        channel: ChannelId,
        mute: ServerMute,
        self_voice: SelfVoice,
    ) {
        self.channels.insert(user, channel);
        self.silenced(user);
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
                self.priority.remove(&user);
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
        self.silenced(user);
        self.self_voice.remove(&user);
    }

    /// `speaking_changed`: ignored outside my voice channel, as
    /// `priority_speaker_changed`.
    pub(crate) fn speaking_changed(
        &mut self,
        user: UserId,
        channel: ChannelId,
        state: SpeakingState,
    ) {
        if !self.concerns_me(user, channel) {
            return;
        }
        match state {
            SpeakingState::Speaking => self.speaking.insert(user),
            SpeakingState::Silent => self.speaking.remove(&user),
        };
    }

    /// Is `channel` mine, and may `user` speak there? They may be unknown
    /// there yet: a guest moved into a reserved channel learns who is in it
    /// only by the `view_refreshed` that follows.
    fn concerns_me(&self, user: UserId, channel: ChannelId) -> bool {
        self.channel_of(self.me) == Some(channel)
            && self.channel_of(user).is_none_or(|place| place == channel)
    }

    /// `priority_speaker_changed`: ignored outside my voice channel.
    pub(crate) fn priority_changed(
        &mut self,
        user: UserId,
        channel: ChannelId,
        state: PriorityState,
    ) {
        if !self.concerns_me(user, channel) {
            return;
        }
        match state {
            PriorityState::Priority => self.priority.insert(user),
            PriorityState::Normal => self.priority.remove(&user),
        };
    }

    /// `view_refreshed`: the snapshot does not say who speaks with priority
    /// (F440), and the server does not tell it again as it does for those who
    /// speak, so what `previous` knew stays true, for those still able to
    /// speak in the channel I have not left.
    pub(crate) fn keep_priority(&mut self, previous: &VoicePresence) {
        let mine = self.channel_of(self.me);
        if mine.is_none() || mine != previous.channel_of(self.me) {
            return;
        }
        self.priority = previous
            .priority
            .iter()
            .copied()
            .filter(|user| self.channel_of(*user) == mine && !self.is_muted(*user))
            .collect();
    }

    /// Does this user speak with priority in my voice channel?
    pub(crate) fn has_priority(&self, user: UserId) -> bool {
        self.priority.contains(&user)
    }

    /// Those who speak with priority in my voice channel, even not known
    /// there yet.
    pub(crate) fn priority_speakers(&self) -> impl Iterator<Item = UserId> {
        self.priority.iter().copied()
    }

    /// The user changes place or leaves: they neither speak nor hold the
    /// priority. If it is me, those who speak in the place I leave no longer
    /// concern me: the server will not tell me their silence.
    fn silenced(&mut self, user: UserId) {
        if user == self.me {
            self.speaking.clear();
            self.priority.clear();
        } else {
            self.speaking.remove(&user);
            self.priority.remove(&user);
        }
    }

    /// New layout: the presence in a deleted channel disappears.
    pub(crate) fn layout_changed(&mut self, channels: &[ChannelInfo]) {
        let known: HashSet<ChannelId> = channels.iter().map(|channel| channel.id).collect();
        self.channels.retain(|_, channel| known.contains(channel));
        let present = &self.channels;
        self.speaking.retain(|user| present.contains_key(user));
        self.self_voice.retain(|user, _| present.contains_key(user));
        // My channel deleted, all its speakers go with it.
        if !present.contains_key(&self.me) {
            self.speaking.clear();
            self.priority.clear();
        }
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

    /// Does this user speak in my voice channel?
    pub(crate) fn is_speaking(&self, user: UserId) -> bool {
        self.speaking.contains(&user)
    }
}

impl super::ServerState {
    /// The session is lost: nobody will tell the silence of those who spoke,
    /// and the state stays shown during the reconnection (F171).
    pub(crate) fn session_lost(&mut self) {
        self.voice.speaking.clear();
        self.voice.priority.clear();
    }
}
