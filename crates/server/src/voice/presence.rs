//! Présence dans les canaux vocaux (F12) : logique pure, sans réseau.
//!
//! Un utilisateur est dans au plus un canal vocal par serveur ; il y est
//! inscrit avec le numéro de sa session, pour qu'une session remplacée ne
//! fasse pas sortir la nouvelle en se fermant.

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, UserId, VoiceState};

/// Session WebSocket d'un utilisateur : seules les requêtes de la session
/// qui a rejoint le canal agissent sur sa place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Participant {
    /// Utilisateur.
    pub(crate) user: UserId,
    /// Numéro de sa session dans le registre.
    pub(crate) serial: u64,
}

/// Place d'un utilisateur dans le vocal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seat {
    channel: ChannelId,
    serial: u64,
}

/// Qui est dans quel canal vocal.
#[derive(Debug, Default)]
pub(crate) struct Presence {
    seats: HashMap<UserId, Seat>,
}

impl Presence {
    /// Inscrit `user` dans `channel` ; rend le canal quitté, s'il était déjà
    /// dans un canal vocal (même le même : rejoindre réinitialise la place).
    pub(crate) fn join(
        &mut self,
        user: UserId,
        serial: u64,
        channel: ChannelId,
    ) -> Option<ChannelId> {
        self.seats
            .insert(user, Seat { channel, serial })
            .map(|seat| seat.channel)
    }

    /// Retire `user` du vocal ; rend le canal quitté. Avec `serial`, ne
    /// retire que si la place appartient à cette session.
    pub(crate) fn leave(&mut self, user: UserId, serial: Option<u64>) -> Option<ChannelId> {
        let seat = *self.seats.get(&user)?;
        if serial.is_some_and(|serial| serial != seat.serial) {
            return None;
        }
        self.seats.remove(&user);
        Some(seat.channel)
    }

    /// Canal vocal de `user`.
    pub(crate) fn channel_of(&self, user: UserId) -> Option<ChannelId> {
        self.seats.get(&user).map(|seat| seat.channel)
    }

    /// Canal vocal de `user`, si sa place appartient à la session `serial`.
    pub(crate) fn channel_of_session(&self, user: UserId, serial: u64) -> Option<ChannelId> {
        self.seats
            .get(&user)
            .filter(|seat| seat.serial == serial)
            .map(|seat| seat.channel)
    }

    /// Membres de `channel`, par identifiant croissant.
    pub(crate) fn members(&self, channel: ChannelId) -> Vec<UserId> {
        let mut members: Vec<UserId> = self
            .seats
            .iter()
            .filter(|(_, seat)| seat.channel == channel)
            .map(|(user, _)| *user)
            .collect();
        members.sort();
        members
    }

    /// Ceux qui entendent `source` : les autres membres de son canal. Sans
    /// allocation, car appelé pour chaque trame relayée.
    pub(crate) fn listeners_of(&self, source: UserId) -> impl Iterator<Item = UserId> + '_ {
        let channel = self.channel_of(source);
        self.seats
            .iter()
            .filter(move |(user, seat)| Some(seat.channel) == channel && **user != source)
            .map(|(user, _)| *user)
    }

    /// Présences, par utilisateur croissant (pour `welcome`).
    pub(crate) fn states(&self) -> Vec<VoiceState> {
        let mut states: Vec<VoiceState> = self
            .seats
            .iter()
            .map(|(user, seat)| VoiceState {
                user_id: *user,
                channel_id: seat.channel,
            })
            .collect();
        states.sort_by_key(|state| state.user_id);
        states
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn channel(id: u64) -> ChannelId {
        ChannelId::new(id).unwrap()
    }

    #[test]
    fn joining_another_channel_leaves_the_previous_one() {
        let mut presence = Presence::default();
        assert_eq!(presence.join(user(1), 1, channel(10)), None);
        assert_eq!(presence.join(user(1), 1, channel(11)), Some(channel(10)));
        assert!(presence.members(channel(10)).is_empty());
        assert_eq!(presence.members(channel(11)), vec![user(1)]);
    }

    #[test]
    fn stale_session_does_not_remove_the_new_one() {
        let mut presence = Presence::default();
        presence.join(user(1), 2, channel(10));
        assert_eq!(presence.leave(user(1), Some(1)), None);
        assert_eq!(presence.channel_of_session(user(1), 1), None);
        assert_eq!(presence.channel_of_session(user(1), 2), Some(channel(10)));
        assert_eq!(presence.channel_of(user(1)), Some(channel(10)));
        assert_eq!(presence.leave(user(1), Some(2)), Some(channel(10)));
        assert_eq!(presence.leave(user(1), None), None);
    }

    #[test]
    fn listeners_are_the_other_members_of_the_same_channel() {
        let mut presence = Presence::default();
        presence.join(user(1), 1, channel(10));
        presence.join(user(2), 2, channel(10));
        presence.join(user(3), 3, channel(10));
        presence.join(user(4), 4, channel(11));
        let listeners = |source| {
            let mut users: Vec<UserId> = presence.listeners_of(source).collect();
            users.sort();
            users
        };
        assert_eq!(listeners(user(1)), vec![user(2), user(3)]);
        assert!(listeners(user(4)).is_empty());
        assert!(listeners(user(9)).is_empty());
        let states = presence.states();
        assert_eq!(states.len(), 4);
        assert_eq!(
            states[3],
            VoiceState {
                user_id: user(4),
                channel_id: channel(11)
            }
        );
    }
}
