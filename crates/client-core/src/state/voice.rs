//! Présence vocale d'un serveur : qui est dans quel canal (F12), qui
//! parle (F25), qui a le micro coupé par un admin (F109) et l'état
//! micro/casque choisi par chacun (F140). Logique pure, tenue par
//! [`super::ServerState`] qui détient déjà les canaux.

use std::collections::{HashMap, HashSet};

use disvoice_protocol::{
    ChannelId, ChannelInfo, SelfVoice, ServerMute, SpeakingState, UserId, VoiceState,
};

/// Canal vocal de chaque utilisateur, locuteurs en cours, micros coupés
/// et état micro/casque.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct VoicePresence {
    channels: HashMap<UserId, ChannelId>,
    speaking: HashSet<UserId>,
    muted: HashSet<UserId>,
    /// État micro/casque des présents ; oublié à la sortie du vocal.
    self_voice: HashMap<UserId, SelfVoice>,
}

impl VoicePresence {
    /// Présence initiale, d'après `welcome`.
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

    /// `voice_joined` : on ne parle pas en arrivant.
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

    /// `self_voice_changed` : ignoré pour un utilisateur hors du vocal.
    pub(crate) fn self_voice_changed(&mut self, user: UserId, state: SelfVoice) {
        if self.channels.contains_key(&user) {
            self.self_voice.insert(user, state);
        }
    }

    /// État micro/casque de cet utilisateur, s'il est en vocal.
    pub(crate) fn self_voice(&self, user: UserId) -> Option<SelfVoice> {
        self.self_voice.get(&user).copied()
    }

    /// `server_mute_changed` : coupé, on ne parle plus.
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

    /// Micro de cet utilisateur coupé par un admin ?
    pub(crate) fn is_muted(&self, user: UserId) -> bool {
        self.muted.contains(&user)
    }

    /// `voice_left` ou déconnexion.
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

    /// Nouvelle disposition : la présence dans un canal supprimé disparaît.
    pub(crate) fn layout_changed(&mut self, channels: &[ChannelInfo]) {
        let known: HashSet<ChannelId> = channels.iter().map(|channel| channel.id).collect();
        self.channels.retain(|_, channel| known.contains(channel));
        let present = &self.channels;
        self.speaking.retain(|user| present.contains_key(user));
        self.self_voice.retain(|user, _| present.contains_key(user));
    }

    /// Canal vocal d'un utilisateur.
    pub(crate) fn channel_of(&self, user: UserId) -> Option<ChannelId> {
        self.channels.get(&user).copied()
    }

    /// Participants d'un canal, par identifiant croissant.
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
