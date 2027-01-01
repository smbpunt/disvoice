//! Presence in voice channels (F12): pure logic, without network.
//!
//! A user is in at most one voice channel per server; they are
//! registered there with the number of their session, so that a replaced session does not
//! remove the new one when it closes. Their seat keeps the mic/headset
//! state they chose (F140), forgotten when they leave voice.

use std::collections::{HashMap, HashSet};

use disvoice_protocol::{ChannelId, SelfVoice, ServerMute, SpeechRight, UserId, VoiceState};

use crate::rights::SessionKey;

/// WebSocket session of a user: only the requests of the session
/// that joined the channel act on their seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Participant {
    /// User.
    pub(crate) user: UserId,
    /// Number of their session in the registry.
    pub(crate) serial: u64,
}

/// Seat of a user in voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Seat {
    /// Voice channel.
    pub(crate) channel: ChannelId,
    /// Number of the session that occupies it.
    pub(crate) serial: u64,
    /// An admin moved a member there who does not see this channel (F110).
    pub(crate) guest: bool,
    /// Mic and headset chosen by the user (F140), for display.
    pub(crate) self_voice: SelfVoice,
    /// May they speak there (F605)? That of the last rights applied.
    pub(crate) speech: SpeechRight,
}

/// Who is in which voice channel.
#[derive(Debug, Default)]
pub(crate) struct Presence {
    seats: HashMap<UserId, Seat>,
}

impl Presence {
    /// Registers `user` at this seat; returns the seat left, if they were
    /// already in a voice channel (even the same: joining resets the
    /// seat).
    pub(crate) fn join(&mut self, user: UserId, seat: Seat) -> Option<Seat> {
        self.seats.insert(user, seat)
    }

    /// Removes `user` from voice; returns the seat left. With `serial`, removes
    /// only if the seat belongs to this session.
    pub(crate) fn leave(&mut self, user: UserId, serial: Option<u64>) -> Option<Seat> {
        let seat = *self.seats.get(&user)?;
        if serial.is_some_and(|serial| serial != seat.serial) {
            return None;
        }
        self.seats.remove(&user);
        Some(seat)
    }

    /// Every seat, by ascending user.
    pub(crate) fn seats(&self) -> Vec<(UserId, Seat)> {
        let seats = self.seats.iter().map(|(user, seat)| (*user, *seat));
        let mut seats: Vec<(UserId, Seat)> = seats.collect();
        seats.sort_by_key(|(user, _)| *user);
        seats
    }

    /// Seat of `user`, whatever their session.
    pub(crate) fn seat_of(&self, user: UserId) -> Option<Seat> {
        self.seats.get(&user).copied()
    }

    /// Voice channel of `user`.
    pub(crate) fn channel_of(&self, user: UserId) -> Option<ChannelId> {
        self.seats.get(&user).map(|seat| seat.channel)
    }

    /// Voice channel of `user`, if their seat belongs to session `serial`.
    pub(crate) fn channel_of_session(&self, user: UserId, serial: u64) -> Option<ChannelId> {
        self.seats
            .get(&user)
            .filter(|seat| seat.serial == serial)
            .map(|seat| seat.channel)
    }

    /// Changes the mic/headset state of the seat of session `serial`; returns
    /// its channel and whether the state changed. Outside voice: `None`.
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

    /// `user`, if they are in voice, may speak there from now on, or not (F605);
    /// did it change?
    pub(crate) fn set_speech(&mut self, user: UserId, speech: SpeechRight) -> bool {
        let Some(seat) = self.seats.get_mut(&user) else {
            return false;
        };
        std::mem::replace(&mut seat.speech, speech) != speech
    }

    /// Members of `channel`, by ascending identifier.
    pub(crate) fn members(&self, channel: ChannelId) -> Vec<UserId> {
        let mut members: Vec<UserId> = self.seated(channel).collect();
        members.sort();
        members
    }

    /// Sessions seated in `channel`, by ascending user.
    pub(crate) fn sessions(&self, channel: ChannelId) -> Vec<SessionKey> {
        let members = self.members(channel).into_iter();
        members.filter_map(|user| self.session_of(user)).collect()
    }

    /// Session that occupies the seat of `user`.
    pub(crate) fn session_of(&self, user: UserId) -> Option<SessionKey> {
        let serial = self.seats.get(&user)?.serial;
        Some(SessionKey { user, serial })
    }

    /// Those who hear `source`: the other members of their channel. Without
    /// allocation, as it is called for each relayed frame.
    pub(crate) fn listeners_of(&self, source: UserId) -> impl Iterator<Item = UserId> + '_ {
        let channel = self.channel_of(source);
        self.seats
            .iter()
            .filter(move |(user, seat)| Some(seat.channel) == channel && **user != source)
            .map(|(user, _)| *user)
    }

    /// Those seated in `channel`, in no order. Without allocation, as it is
    /// called for each frame of music.
    pub(crate) fn seated(&self, channel: ChannelId) -> impl Iterator<Item = UserId> + '_ {
        let seats = self.seats.iter();
        let there = seats.filter(move |(_, seat)| seat.channel == channel);
        there.map(|(user, _)| *user)
    }

    /// Presences, by increasing user (for `welcome`), with the
    /// mute and the mic/headset state of each.
    pub(crate) fn states(&self, muted: &HashSet<UserId>) -> Vec<VoiceState> {
        let mut states: Vec<VoiceState> = self
            .seats
            .iter()
            .map(|(user, seat)| VoiceState {
                user_id: *user,
                channel_id: seat.channel,
                server_mute: mute_of(muted, *user),
                self_voice: seat.self_voice,
                speech: seat.speech,
            })
            .collect();
        states.sort_by_key(|state| state.user_id);
        states
    }
}

/// Mute of a user according to the set of muted users (F108).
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
            speech: SpeechRight::Allowed,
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
                speech: SpeechRight::Allowed,
            }
        );
        assert_eq!(states[0].server_mute, ServerMute::Unmuted);
    }

    /// F140: the mic/headset state belongs to the session that joined, and
    /// is lost with the seat.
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
