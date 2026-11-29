//! Présence vocale d'un serveur : qui est dans quel canal (F12), qui
//! parle (F25) et qui a le micro coupé par un admin (F109). Logique pure,
//! tenue par [`super::ServerState`] qui détient déjà les canaux.

use std::collections::{HashMap, HashSet};

use disvoice_protocol::{ChannelId, ChannelInfo, ServerMute, SpeakingState, UserId, VoiceState};

/// Canal vocal de chaque utilisateur, locuteurs en cours et micros coupés.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct VoicePresence {
    channels: HashMap<UserId, ChannelId>,
    speaking: HashSet<UserId>,
    muted: HashSet<UserId>,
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
        }
    }

    /// `voice_joined` : on ne parle pas en arrivant.
    pub(crate) fn joined(&mut self, user: UserId, channel: ChannelId, mute: ServerMute) {
        self.channels.insert(user, channel);
        self.speaking.remove(&user);
        self.mute_changed(user, mute);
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
