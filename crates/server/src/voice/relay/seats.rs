//! Seats in voice and voice moderation: join, leave, be
//! moved or removed by a moderator (F110, F111, F600), mic muted (F108), chosen
//! mic/headset state (F140). Each arrival and each departure carries its
//! reason (F136); each departure stops the videos of the leaver (F124,
//! F476) and ends their priority (F441).

use std::time::Instant;

use disvoice_protocol::{
    ChannelId, ErrorCode, SelfVoice, ServerMessage, ServerMute, ShareStopReason, TrackSource,
    UserId, VoiceJoinReason, VoiceLeaveReason,
};

use super::{Notice, Relay, voice_key};
use crate::hub::Person;
use crate::rights::{Gesture, Seated};
use crate::voice::MuteRevision;
use crate::voice::demux::RouteChange;
use crate::voice::presence::{Participant, Seat, mute_of};
use crate::voice::screen::VoiceEvent;

impl Relay {
    /// `user` joins `channel` with their mic/headset state; they first leave
    /// their previous channel (`left`). A channel that does not exist or that
    /// they do not see: `not_found`; a text one: `invalid_state`.
    pub(crate) fn join(
        &mut self,
        Participant { user, serial }: Participant,
        channel: ChannelId,
        self_voice: SelfVoice,
        now: Instant,
    ) -> Result<(), ErrorCode> {
        self.rights.may_join(user, channel)?;
        let seat = Seat {
            channel,
            serial,
            guest: false,
            self_voice,
            speech: self.rights.speech_right((user, false), channel),
        };
        self.seat_in(user, seat, VoiceJoinReason::Joined, now);
        Ok(())
    }

    /// `set_self_voice` (F140): only the session that joined the channel
    /// changes its state; outside voice, `invalid_state`. A change is
    /// broadcast to those who see the channel; the same state announces nothing.
    /// Mic or headset off, their speech and their priority end (F171, F441).
    pub(crate) fn set_self_voice(
        &mut self,
        Participant { user, serial }: Participant,
        state: SelfVoice,
    ) -> Result<(), ErrorCode> {
        let (channel, changed) = self
            .presence
            .set_self_voice(user, serial, state)
            .ok_or(ErrorCode::InvalidState)?;
        if changed {
            let message = ServerMessage::SelfVoiceChanged {
                user_id: user,
                channel_id: channel,
                state,
            };
            self.notices.push(Notice::Channel(channel, message));
        }
        match state {
            SelfVoice::Open => {}
            SelfVoice::Muted | SelfVoice::Deafened | SelfVoice::Unknown => {
                self.end_priority(user);
                self.end_speaking(user);
            }
        }
        Ok(())
    }

    /// `by`, if they may, moves `user` to `channel` (F110). Where they would
    /// not see the channel, they are invited: without seeing its chat, and the
    /// registry learns it before any message of this channel. They are
    /// notified (`voice_moved`), then their WebRTC session is closed. Outside voice, or already in this channel:
    /// `invalid_state`, without invitation.
    pub(crate) fn move_voice(
        &mut self,
        (by, user): (UserId, UserId),
        channel: ChannelId,
        now: Instant,
    ) -> Result<(), ErrorCode> {
        let people = (self.seated(by), self.seated(user));
        let guest = self.rights.may_move(people.0, people.1, channel)?;
        let seat = self.presence.seat_of(user).ok_or(ErrorCode::InvalidState)?;
        if seat.channel == channel {
            return Err(ErrorCode::InvalidState);
        }
        // Invited before the messages of the reserved channel, and only if the
        // move takes place: a refusal shows nothing of this channel.
        if guest {
            self.notices.push(Notice::GuestEntered(user, channel));
        }
        // Notified afterwards: their client knows that the departure that follows is not
        // a voice exit, and reopens its session in this channel.
        let moved = ServerMessage::VoiceMoved {
            channel_id: channel,
        };
        self.notices.push(Notice::To(user, moved));
        let moved = Seat {
            channel,
            guest,
            speech: self.rights.speech_right((user, guest), channel),
            ..seat
        };
        self.seat_in(user, moved, VoiceJoinReason::Moved, now);
        Ok(())
    }

    /// `by`, if they may, kicks `user`: they leave voice, if they are there.
    pub(crate) fn kick(
        &mut self,
        (by, user): (UserId, UserId),
        now: Instant,
    ) -> Result<(), ErrorCode> {
        let seat = self.seated(user).1;
        let met = self.rights.met_in_voice(self.seated(by), seat);
        self.rights.roles().act_on(by, (user, met), Gesture::Kick)?;
        self.leave(user, VoiceLeaveReason::Kicked, now);
        Ok(())
    }

    /// `by`, if they may, removes `user` from voice (F111); outside voice:
    /// `invalid_state`.
    pub(crate) fn remove(
        &mut self,
        (by, user): (UserId, UserId),
        now: Instant,
    ) -> Result<(), ErrorCode> {
        let (by, target) = (self.seated(by), self.seated(user));
        self.rights
            .act_in_voice(by, target, Gesture::RemoveFromVoice)?;
        let seat = self
            .presence
            .leave(user, None)
            .ok_or(ErrorCode::InvalidState)?;
        self.vacate(user, seat, VoiceLeaveReason::Removed, now);
        Ok(())
    }

    /// May `by` mute `user`, or give their microphone back (F108, F600)?
    /// Judged again by the write, which knows nobody's seat.
    pub(crate) fn can_mute(&self, (by, user): (UserId, UserId)) -> Result<(), ErrorCode> {
        let (by, target) = (self.seated(by), self.seated(user));
        self.rights.act_in_voice(by, target, Gesture::Mute)?;
        Ok(())
    }

    /// This user, and where they are in voice.
    pub(super) fn seated(&self, user: UserId) -> Seated {
        (user, self.presence.seat_of(user).map(|seat| seat.channel))
    }

    /// `user` leaves voice for this reason (request, kick, channel lost…).
    pub(crate) fn leave(&mut self, user: UserId, reason: VoiceLeaveReason, now: Instant) {
        if let Some(seat) = self.presence.leave(user, None) {
            self.vacate(user, seat, reason, now);
        }
    }

    /// End of session `serial`: `user` leaves voice only if their
    /// seat belongs to this session (a replaced session does not make
    /// the new one leave).
    pub(crate) fn disconnect(
        &mut self,
        Participant { user, serial }: Participant,
        reason: VoiceLeaveReason,
        now: Instant,
    ) {
        if let Some(seat) = self.presence.leave(user, Some(serial)) {
            self.vacate(user, seat, reason, now);
        }
    }

    /// Mutes or unmutes the mic of `user` (F108) through the numbered write
    /// `revision`; an order older than the last one applied is ignored.
    /// Applied, it is announced to those who see them (`server_mute_changed`, F602); muted
    /// while they speak, the user is announced silent to those present, and
    /// they lose their priority (F441).
    pub(crate) fn set_mute(&mut self, user: UserId, state: ServerMute, revision: MuteRevision) {
        if !self.mutes.apply(user, state, revision) {
            return;
        }
        let changed = ServerMessage::ServerMuteChanged {
            user_id: user,
            state,
        };
        let seat = self.seated(user).1;
        self.notices
            .push(Notice::Seen(Person { user, seat }, changed));
        let muted = state == ServerMute::Muted;
        if muted {
            self.end_priority(user);
            self.end_speaking(user);
        }
        if let Some(peer) = self.peers.get_mut(&user) {
            peer.set_muted(muted);
        }
    }

    /// Registers `user` at this seat: they leave the previous one (`left`, or
    /// `moved` for a move), the other members receive a track
    /// for their voice and their arrival is announced with its reason. They
    /// then learn who speaks there (F171), and who with priority (F440).
    fn seat_in(&mut self, user: UserId, seat: Seat, reason: VoiceJoinReason, now: Instant) {
        if let Some(previous) = self.presence.join(user, seat) {
            let left = match reason {
                VoiceJoinReason::Joined | VoiceJoinReason::Unknown => VoiceLeaveReason::Left,
                VoiceJoinReason::Moved => VoiceLeaveReason::Moved,
            };
            self.depart(user, previous, left, now);
        }
        let who = Participant {
            user,
            serial: seat.serial,
        };
        let seated = VoiceEvent::Seated {
            who,
            channel: seat.channel,
            guest: seat.guest,
        };
        self.tell_screen(seated.clone());
        let listeners: Vec<UserId> = self.presence.listeners_of(user).collect();
        for listener in listeners {
            if let Some(peer) = self.peers.get_mut(&listener) {
                peer.tracks_mut()
                    .open(TrackSource::Member { user_id: user });
            }
            self.renegotiate(listener, now);
        }
        // Seen by the others before their arrival, even when invisible
        // (F286); a move keeps them seated.
        self.notices.push(Notice::InVoice(user, Some(seat.channel)));
        let joined = ServerMessage::VoiceJoined {
            user_id: user,
            channel_id: seat.channel,
            server_mute: mute_of(self.mutes.set(), user),
            self_voice: seat.self_voice,
            speech: seat.speech,
            reason,
        };
        self.notices.push(Notice::Channel(seat.channel, joined));
        self.tell_speakers(user, seat.channel);
        self.tell_priorities(user, seat.channel);
        self.notices.push(Notice::Seat(seated));
    }

    /// `user` leaves voice: their departure is announced, then they are no
    /// longer seated, which hides an invisible user again (F286).
    fn vacate(&mut self, user: UserId, seat: Seat, reason: VoiceLeaveReason, now: Instant) {
        self.depart(user, seat, reason, now);
        self.notices.push(Notice::InVoice(user, None));
    }

    /// Closes the session of `user`, ends their priority, stops their videos, removes their voice from the
    /// other members of their channel and announces their departure; a guest then
    /// loses the channel. Their seat is already freed.
    fn depart(&mut self, user: UserId, seat: Seat, reason: VoiceLeaveReason, now: Instant) {
        let channel = seat.channel;
        self.end_priority(user);
        // `voice_left` says that they no longer speak.
        self.speaking.end(user);
        if let Some(mut peer) = self.peers.remove(&user) {
            peer.close();
            self.route(RouteChange::Forget(voice_key(user)));
            self.closing.push(peer);
        }
        // The `screen` session closes; what they were watching stops, and
        // their videos if they had any.
        self.views.left(user);
        self.tell_screen(VoiceEvent::Left(user));
        self.stop_videos_of(user, ShareStopReason::LeftVoice);
        for member in self.presence.members(channel) {
            if let Some(peer) = self.peers.get_mut(&member) {
                peer.tracks_mut()
                    .stop(TrackSource::Member { user_id: user }, now);
            }
            self.renegotiate(member, now);
        }
        let left = ServerMessage::VoiceLeft {
            user_id: user,
            channel_id: channel,
            reason,
        };
        // Whoever leaves learns their own departure once, even if they no longer
        // see the channel (`restricted`, F136), as long as their session is
        // open.
        self.notices.push(Notice::Departure(channel, user, left));
        if seat.guest {
            self.notices.push(Notice::GuestLeft(user, channel));
        }
        self.notices.push(Notice::Seat(VoiceEvent::Left(user)));
    }
}
