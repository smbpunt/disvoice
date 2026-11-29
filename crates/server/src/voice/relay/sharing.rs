//! Partages d'écran annoncés (F118, F120, F124) : signalisation et état.
//! Les règles vivent dans `voice::shares` ; ici, leurs effets sur la
//! présence et les diffusions. La tâche de l'écran, qui relaie le média,
//! apprend chaque changement (`VoiceEvent`).

use disvoice_protocol::{
    ChannelId, ErrorCode, ServerMessage, ShareAudio, ShareSource, ShareStopReason, UserId,
};

use super::{Notice, Relay};
use crate::voice::VoiceSnapshot;
use crate::voice::presence::Participant;
use crate::voice::screen::VoiceEvent;

impl Relay {
    /// Canal vocal de la session de `who`, s'il y est.
    pub(crate) fn seat_channel(
        &self,
        Participant { user, serial }: Participant,
    ) -> Option<ChannelId> {
        self.presence.channel_of_session(user, serial)
    }

    /// Annonce le partage de `who` dans `channel`, où son droit de partager
    /// a été vérifié ; `invalid_state` s'il n'y est plus.
    pub(crate) fn start_share(
        &mut self,
        who: Participant,
        channel: ChannelId,
        source: ShareSource,
        audio: ShareAudio,
    ) -> Result<(), ErrorCode> {
        if self.seat_channel(who) != Some(channel) {
            return Err(ErrorCode::InvalidState);
        }
        let share = self.shares.start(who.user, channel, source, audio)?;
        self.tell_screen(VoiceEvent::ShareStarted(who.user, audio));
        let started = ServerMessage::ShareStarted { share };
        self.notices.push(Notice::Channel(channel, started));
        Ok(())
    }

    /// Arrête le partage de `sharer` ; `not_found` s'il ne partage pas.
    pub(crate) fn stop_share(
        &mut self,
        sharer: UserId,
        reason: ShareStopReason,
    ) -> Result<(), ErrorCode> {
        let share = self.shares.stop(sharer).ok_or(ErrorCode::NotFound)?;
        self.tell_screen(VoiceEvent::ShareStopped(sharer));
        self.announce_stop(share.user_id, share.channel_id, reason);
        Ok(())
    }

    /// Arrête les partages de ces utilisateurs, s'ils partagent encore.
    pub(crate) fn stop_shares(&mut self, sharers: &[UserId], reason: ShareStopReason) {
        for sharer in sharers {
            // Un partage déjà arrêté entre-temps n'a rien à annoncer.
            let _ = self.stop_share(*sharer, reason);
        }
    }

    /// `who` regarde le partage de `sharer` (F120).
    pub(crate) fn watch(&mut self, who: Participant, sharer: UserId) -> Result<(), ErrorCode> {
        let seat = self.seat_channel(who);
        self.shares.watch(who.user, seat, sharer)?;
        self.tell_screen(VoiceEvent::Watch {
            viewer: who.user,
            sharer,
        });
        Ok(())
    }

    /// `who` ne regarde plus rien.
    pub(crate) fn unwatch(&mut self, who: Participant) {
        self.shares.unwatch(who.user);
        self.tell_screen(VoiceEvent::Unwatch(who.user));
    }

    /// Présences et partages, pour `welcome` et `view_refreshed`.
    pub(crate) fn snapshot(&self) -> VoiceSnapshot {
        VoiceSnapshot {
            states: self.presence.states(self.mutes.set()),
            shares: self.shares.all(),
        }
    }

    /// Diffuse l'arrêt d'un partage à ceux qui voient son canal.
    pub(super) fn announce_stop(
        &mut self,
        user: UserId,
        channel: ChannelId,
        reason: ShareStopReason,
    ) {
        let stopped = ServerMessage::ShareStopped {
            user_id: user,
            channel_id: channel,
            reason,
        };
        self.notices.push(Notice::Channel(channel, stopped));
    }
}
