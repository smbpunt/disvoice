//! Places dans le vocal et modération vocale : rejoindre, quitter, être
//! déplacé ou sorti par un admin (F110, F111), micro coupé (F108), état
//! micro/casque choisi (F140). Chaque arrivée et chaque départ porte sa
//! raison (F136) ; chaque départ arrête le partage du partant (F124).

use disvoice_protocol::{
    ChannelId, ErrorCode, SelfVoice, ServerMessage, ServerMute, ShareStopReason, SpeakingState,
    UserId, VoiceJoinReason, VoiceLeaveReason,
};

use super::{Notice, Relay, voice_key};
use crate::voice::demux::RouteChange;
use crate::voice::presence::{Participant, Seat, mute_of};
use crate::voice::screen::VoiceEvent;
use crate::voice::{Eviction, MuteRevision};

impl Relay {
    /// `user` rejoint `channel` avec son état micro/casque ; il quitte
    /// d'abord son canal précédent (`left`).
    pub(crate) fn join(
        &mut self,
        Participant { user, serial }: Participant,
        channel: ChannelId,
        self_voice: SelfVoice,
    ) {
        let seat = Seat {
            channel,
            serial,
            guest: false,
            self_voice,
        };
        self.seat_in(user, seat, VoiceJoinReason::Joined);
    }

    /// `set_self_voice` (F140) : seule la session qui a rejoint le canal
    /// change son état ; hors du vocal, `invalid_state`. Un changement est
    /// diffusé à ceux qui voient le canal ; le même état n'annonce rien.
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
        Ok(())
    }

    /// Un admin déplace `user` vers `channel` (F110) ; `guest` : il y est
    /// invité, sans en voir le chat, et le registre l'apprend avant tout
    /// message de ce canal. Il en est prévenu (`voice_moved`), puis sa
    /// session WebRTC est fermée. Hors vocal, ou déjà dans ce canal :
    /// `invalid_state`, sans invitation.
    pub(crate) fn move_voice(
        &mut self,
        user: UserId,
        channel: ChannelId,
        guest: bool,
    ) -> Result<(), ErrorCode> {
        let seat = self.presence.seat_of(user).ok_or(ErrorCode::InvalidState)?;
        if seat.channel == channel {
            return Err(ErrorCode::InvalidState);
        }
        // Invité avant les messages du canal réservé, et seulement si le
        // déplacement a lieu : un refus ne montre rien de ce canal.
        if guest {
            self.notices.push(Notice::GuestEntered(user, channel));
        }
        // Prévenu ensuite : son client sait que le départ qui suit n'est
        // pas une sortie du vocal, et rouvre sa session dans ce canal.
        let moved = ServerMessage::VoiceMoved {
            channel_id: channel,
        };
        self.notices.push(Notice::To(user, moved));
        let moved = Seat {
            channel,
            guest,
            ..seat
        };
        self.seat_in(user, moved, VoiceJoinReason::Moved);
        Ok(())
    }

    /// Un admin sort `user` du vocal (F111) ; hors vocal : `invalid_state`.
    pub(crate) fn remove(&mut self, user: UserId) -> Result<(), ErrorCode> {
        let seat = self
            .presence
            .leave(user, None)
            .ok_or(ErrorCode::InvalidState)?;
        self.depart(user, seat, VoiceLeaveReason::Removed);
        Ok(())
    }

    /// `user` quitte le vocal pour cette raison (requête, expulsion…).
    pub(crate) fn leave(&mut self, user: UserId, reason: VoiceLeaveReason) {
        if let Some(seat) = self.presence.leave(user, None) {
            self.depart(user, seat, reason);
        }
    }

    /// Fin de la session `serial` : `user` quitte le vocal seulement si sa
    /// place appartient à cette session (une session remplacée ne fait pas
    /// sortir la nouvelle).
    pub(crate) fn disconnect(
        &mut self,
        Participant { user, serial }: Participant,
        reason: VoiceLeaveReason,
    ) {
        if let Some(seat) = self.presence.leave(user, Some(serial)) {
            self.depart(user, seat, reason);
        }
    }

    /// Libère ces places (canal supprimé ou devenu invisible pour son
    /// occupant) ; une place déjà quittée ou changée est ignorée.
    pub(crate) fn evict(&mut self, evictions: &[Eviction]) {
        for eviction in evictions {
            if self.presence.channel_of(eviction.user) == Some(eviction.channel) {
                self.leave(eviction.user, eviction.reason);
            }
        }
    }

    /// Coupe ou rétablit le micro de `user` (F108) par l'écriture numérotée
    /// `revision` ; un ordre plus ancien que le dernier appliqué est ignoré.
    /// Appliqué, il est annoncé à tous (`server_mute_changed`) ; coupé en
    /// vocal, l'utilisateur est annoncé silencieux à son canal.
    pub(crate) fn set_mute(&mut self, user: UserId, state: ServerMute, revision: MuteRevision) {
        if !self.mutes.apply(user, state, revision) {
            return;
        }
        let changed = ServerMessage::ServerMuteChanged {
            user_id: user,
            state,
        };
        self.notices.push(Notice::Everyone(changed));
        let muted = state == ServerMute::Muted;
        if let Some(peer) = self.peers.get_mut(&user) {
            peer.set_muted(muted);
        }
        if let (true, Some(channel)) = (muted, self.presence.channel_of(user)) {
            let silent = ServerMessage::SpeakingChanged {
                user_id: user,
                channel_id: channel,
                state: SpeakingState::Silent,
            };
            self.notices.push(Notice::Channel(channel, silent));
        }
    }

    /// Inscrit `user` à cette place : il quitte la précédente (`left`, ou
    /// `moved` pour un déplacement), les autres membres reçoivent une piste
    /// pour sa voix et son arrivée est annoncée avec sa raison.
    fn seat_in(&mut self, user: UserId, seat: Seat, reason: VoiceJoinReason) {
        if let Some(previous) = self.presence.join(user, seat) {
            let left = match reason {
                VoiceJoinReason::Joined => VoiceLeaveReason::Left,
                VoiceJoinReason::Moved => VoiceLeaveReason::Moved,
            };
            self.depart(user, previous, left);
        }
        self.tell_screen(VoiceEvent::Seated(Participant {
            user,
            serial: seat.serial,
        }));
        let listeners: Vec<UserId> = self.presence.listeners_of(user).collect();
        for listener in listeners {
            if let Some(peer) = self.peers.get_mut(&listener) {
                peer.tracks_mut().open(user);
            }
            self.renegotiate(listener);
        }
        let joined = ServerMessage::VoiceJoined {
            user_id: user,
            channel_id: seat.channel,
            server_mute: mute_of(self.mutes.set(), user),
            self_voice: seat.self_voice,
            reason,
        };
        self.notices.push(Notice::Channel(seat.channel, joined));
    }

    /// Ferme la session de `user`, arrête son partage, retire sa voix des
    /// autres membres de son canal et annonce son départ ; un invité perd
    /// ensuite le canal. Sa place est déjà libérée.
    fn depart(&mut self, user: UserId, seat: Seat, reason: VoiceLeaveReason) {
        let channel = seat.channel;
        if let Some(mut peer) = self.peers.remove(&user) {
            peer.close();
            self.route(RouteChange::Forget(voice_key(user)));
            self.closing.push(peer);
        }
        // La session `screen` se ferme, le partage et ce qu'il regardait
        // s'arrêtent aussi côté écran.
        self.tell_screen(VoiceEvent::Left(user));
        if let Some(share) = self.shares.left_voice(user) {
            self.announce_stop(share.user_id, share.channel_id, ShareStopReason::LeftVoice);
        }
        for member in self.presence.members(channel) {
            if let Some(peer) = self.peers.get_mut(&member) {
                peer.tracks_mut().stop(user);
            }
            self.renegotiate(member);
        }
        let left = ServerMessage::VoiceLeft {
            user_id: user,
            channel_id: channel,
            reason,
        };
        // Qui part apprend son propre départ une seule fois, même s'il ne
        // voit plus le canal (`restricted`, F136), tant que sa session est
        // ouverte.
        self.notices.push(Notice::Departure(channel, user, left));
        if seat.guest {
            self.notices.push(Notice::GuestLeft(user, channel));
        }
    }
}
