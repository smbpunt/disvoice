//! Présence vocale d'un serveur : qui est dans quel canal (F12) et qui
//! parle (F25). Logique pure, tenue par [`super::ServerState`] qui détient
//! déjà les canaux.

use std::collections::{HashMap, HashSet};

use disvoice_protocol::{ChannelId, ChannelInfo, SpeakingState, UserId, VoiceState};

/// Canal vocal de chaque utilisateur et locuteurs en cours.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct VoicePresence {
    channels: HashMap<UserId, ChannelId>,
    speaking: HashSet<UserId>,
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
        }
    }

    /// `voice_joined` : on ne parle pas en arrivant.
    pub(crate) fn joined(&mut self, user: UserId, channel: ChannelId) {
        self.channels.insert(user, channel);
        self.speaking.remove(&user);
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
