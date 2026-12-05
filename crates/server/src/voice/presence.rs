//! Présence dans les canaux vocaux (F12) : logique pure, sans réseau.
//!
//! Un utilisateur est dans au plus un canal vocal par serveur ; il y est
//! inscrit avec le numéro de sa session, pour qu'une session remplacée ne
//! fasse pas sortir la nouvelle en se fermant. Sa place garde l'état
//! micro/casque qu'il a choisi (F140), oublié à sa sortie du vocal.

use std::collections::{HashMap, HashSet};

use disvoice_protocol::{ChannelId, SelfVoice, ServerMute, UserId, VoiceState};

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
pub(crate) struct Seat {
    /// Canal vocal.
    pub(crate) channel: ChannelId,
    /// Numéro de la session qui l'occupe.
    pub(crate) serial: u64,
    /// Un admin y a déplacé un membre qui ne voit pas ce canal (F110).
    pub(crate) guest: bool,
    /// Micro et casque choisis par l'utilisateur (F140), pour l'affichage.
    pub(crate) self_voice: SelfVoice,
}

/// Qui est dans quel canal vocal.
#[derive(Debug, Default)]
pub(crate) struct Presence {
    seats: HashMap<UserId, Seat>,
}

impl Presence {
    /// Inscrit `user` à cette place ; rend la place quittée, s'il était
    /// déjà dans un canal vocal (même le même : rejoindre réinitialise la
    /// place).
    pub(crate) fn join(&mut self, user: UserId, seat: Seat) -> Option<Seat> {
        self.seats.insert(user, seat)
    }

    /// Retire `user` du vocal ; rend la place quittée. Avec `serial`, ne
    /// retire que si la place appartient à cette session.
    pub(crate) fn leave(&mut self, user: UserId, serial: Option<u64>) -> Option<Seat> {
        let seat = *self.seats.get(&user)?;
        if serial.is_some_and(|serial| serial != seat.serial) {
            return None;
        }
        self.seats.remove(&user);
        Some(seat)
    }

    /// Place de `user`, quelle que soit sa session.
    pub(crate) fn seat_of(&self, user: UserId) -> Option<Seat> {
        self.seats.get(&user).copied()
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

    /// Change l'état micro/casque de la place de la session `serial` ; rend
    /// son canal et si l'état a changé. Hors du vocal : `None`.
    pub(crate) fn set_self_voice(
        &mut self,
        user: UserId,
        serial: u64,
        state: SelfVoice,
    ) -> Option<(ChannelId, bool)> {
        let seat = self
            .seats
            .get_mut(&user)
            .filter(|seat| seat.serial == serial)?;
        let changed = seat.self_voice != state;
        seat.self_voice = state;
        Some((seat.channel, changed))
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

    /// Présences, par utilisateur croissant (pour `welcome`), avec la
    /// coupure et l'état micro/casque de chacun.
    pub(crate) fn states(&self, muted: &HashSet<UserId>) -> Vec<VoiceState> {
        let mut states: Vec<VoiceState> = self
            .seats
            .iter()
            .map(|(user, seat)| VoiceState {
                user_id: *user,
                channel_id: seat.channel,
                server_mute: mute_of(muted, *user),
                self_voice: seat.self_voice,
            })
            .collect();
        states.sort_by_key(|state| state.user_id);
        states
    }
}

/// Coupure d'un utilisateur selon l'ensemble des coupés (F108).
pub(crate) fn mute_of(muted: &HashSet<UserId>, user: UserId) -> ServerMute {
    if muted.contains(&user) {
        ServerMute::Muted
    } else {
        ServerMute::Unmuted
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

    fn seat(serial: u64, room: u64) -> Seat {
        Seat {
            channel: channel(room),
            serial,
            guest: false,
            self_voice: SelfVoice::Open,
        }
    }

    #[test]
    fn joining_another_channel_leaves_the_previous_one() {
        let mut presence = Presence::default();
        assert_eq!(presence.join(user(1), seat(1, 10)), None);
        assert_eq!(presence.join(user(1), seat(1, 11)), Some(seat(1, 10)));
        assert!(presence.members(channel(10)).is_empty());
        assert_eq!(presence.members(channel(11)), vec![user(1)]);
    }

    #[test]
    fn stale_session_does_not_remove_the_new_one() {
        let mut presence = Presence::default();
        presence.join(user(1), seat(2, 10));
        assert_eq!(presence.leave(user(1), Some(1)), None);
        assert_eq!(presence.channel_of_session(user(1), 1), None);
        assert_eq!(presence.channel_of_session(user(1), 2), Some(channel(10)));
        assert_eq!(presence.channel_of(user(1)), Some(channel(10)));
        assert_eq!(presence.leave(user(1), Some(2)), Some(seat(2, 10)));
        assert_eq!(presence.leave(user(1), None), None);
    }

    #[test]
    fn listeners_are_the_other_members_of_the_same_channel() {
        let mut presence = Presence::default();
        presence.join(user(1), seat(1, 10));
        presence.join(user(2), seat(2, 10));
        presence.join(user(3), seat(3, 10));
        presence.join(user(4), seat(4, 11));
        let listeners = |source| {
            let mut users: Vec<UserId> = presence.listeners_of(source).collect();
            users.sort();
            users
        };
        assert_eq!(listeners(user(1)), vec![user(2), user(3)]);
        assert!(listeners(user(4)).is_empty());
        assert!(listeners(user(9)).is_empty());
        let muted = HashSet::from([user(4)]);
        let states = presence.states(&muted);
        assert_eq!(states.len(), 4);
        assert_eq!(
            states[3],
            VoiceState {
                user_id: user(4),
                channel_id: channel(11),
                server_mute: ServerMute::Muted,
                self_voice: SelfVoice::Open,
            }
        );
        assert_eq!(states[0].server_mute, ServerMute::Unmuted);
    }

    /// F140 : l'état micro/casque appartient à la session qui a rejoint, et
    /// se perd avec la place.
    #[test]
    fn self_voice_follows_the_seat_of_the_session() {
        let mut presence = Presence::default();
        assert_eq!(presence.set_self_voice(user(1), 1, SelfVoice::Muted), None);
        presence.join(user(1), seat(2, 10));
        assert_eq!(presence.set_self_voice(user(1), 1, SelfVoice::Muted), None);
        assert_eq!(
            presence.set_self_voice(user(1), 2, SelfVoice::Deafened),
            Some((channel(10), true))
        );
        assert_eq!(
            presence.set_self_voice(user(1), 2, SelfVoice::Deafened),
            Some((channel(10), false))
        );
        assert_eq!(
            presence.states(&HashSet::new())[0].self_voice,
            SelfVoice::Deafened
        );
        presence.leave(user(1), None);
        presence.join(user(1), seat(2, 10));
        assert_eq!(
            presence.seat_of(user(1)).unwrap().self_voice,
            SelfVoice::Open
        );
    }
}
