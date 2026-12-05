//! Accès à la tâche du vocal (et, pour la session `screen`, à celle de
//! l'écran) depuis les sessions WebSocket : une commande par requête.

use std::net::IpAddr;

use disvoice_protocol::{
    ChannelId, ErrorCode, IceCandidateLine, SelfVoice, SessionDescription, SpeakingState, UserId,
    VideoBitrate, VoiceLeaveReason, VoiceState,
};
use tokio::sync::{mpsc, oneshot};

use super::orders::{Eviction, Moderation, SeatChange, ShareOrder, VoiceSnapshot};
use super::presence::Participant;
use super::screen::ScreenHandle;

/// Réponse à une requête vocale.
pub(super) type Reply = oneshot::Sender<Result<(), ErrorCode>>;

/// Commande passée à la tâche du vocal.
pub(super) enum Command {
    Seat {
        change: SeatChange,
        reply: Reply,
    },
    Offer {
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
        reply: Reply,
    },
    Answer {
        who: Participant,
        sdp: SessionDescription,
        reply: Reply,
    },
    Candidate {
        who: Participant,
        candidate: IceCandidateLine,
        reply: Reply,
    },
    Speaking {
        who: Participant,
        state: SpeakingState,
        reply: Reply,
    },
    Snapshot {
        reply: oneshot::Sender<VoiceSnapshot>,
    },
    Moderate {
        order: Moderation,
        reply: Reply,
    },
    Share {
        order: ShareOrder,
        reply: Reply,
    },
    SeatOf {
        who: Participant,
        reply: oneshot::Sender<Option<ChannelId>>,
    },
}

/// La tâche du vocal s'est arrêtée.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("tâche du vocal arrêtée")]
pub(crate) struct VoiceClosed;

/// Accès à la tâche du vocal, clonable entre les sessions.
#[derive(Clone)]
pub(crate) struct VoiceHandle {
    pub(super) commands: mpsc::Sender<Command>,
    pub(super) screen: ScreenHandle,
}

impl VoiceHandle {
    /// `who` rejoint le canal vocal `channel` (déjà vérifié) avec son état
    /// micro/casque ; il quitte le précédent. `voice_joined` (et
    /// `voice_left`) diffusés.
    pub(crate) async fn join(
        &self,
        who: Participant,
        channel: ChannelId,
        self_voice: SelfVoice,
    ) -> Result<(), ErrorCode> {
        self.seat(SeatChange::Join(who, channel, self_voice)).await
    }

    /// `user` quitte le vocal pour cette raison, quelle que soit sa
    /// session : requête `leave_voice`, `join_voice` vers un canal supprimé
    /// ou réservé entre-temps, expulsion ou bannissement. La réponse arrive
    /// une fois `voice_left` remis au registre : l'appelant peut ensuite
    /// annoncer la déconnexion (`user_disconnected`).
    pub(crate) async fn leave(
        &self,
        user: UserId,
        reason: VoiceLeaveReason,
    ) -> Result<(), ErrorCode> {
        self.seat(SeatChange::Leave(user, reason)).await
    }

    /// Fin d'une session : l'utilisateur quitte le vocal si sa place
    /// appartient à cette session. La réponse arrive une fois `voice_left`
    /// remis au registre, avant que la session n'en sorte.
    pub(crate) async fn disconnect(
        &self,
        who: Participant,
        reason: VoiceLeaveReason,
    ) -> Result<(), VoiceClosed> {
        // Pas d'erreur journalisée : à l'arrêt du serveur, la tâche du
        // vocal peut s'arrêter avant les sessions.
        let (reply, response) = oneshot::channel();
        let change = SeatChange::Disconnect(who, reason);
        let command = Command::Seat { change, reply };
        self.commands.send(command).await.map_err(|_| VoiceClosed)?;
        // Une fin de session est toujours acceptée par le relais.
        let _accepted = response.await.map_err(|_| VoiceClosed)?;
        Ok(())
    }

    /// `set_self_voice` (F140) ; hors du vocal, `invalid_state`.
    pub(crate) async fn set_self_voice(
        &self,
        who: Participant,
        state: SelfVoice,
    ) -> Result<(), ErrorCode> {
        self.seat(SeatChange::SetSelfVoice(who, state)).await
    }

    /// Libère ces places (canal supprimé, devenu réservé, rôle perdu) :
    /// leurs occupants quittent le canal (`voice_left`, avec la raison de
    /// chacune). La réponse arrive une fois les départs remis au registre,
    /// avant toute diffusion ultérieure de l'appelant.
    pub(crate) async fn evict(&self, evictions: Vec<Eviction>) -> Result<(), ErrorCode> {
        self.seat(SeatChange::Evict(evictions)).await
    }

    /// Offre SDP du client pour sa session `screen` (F117, F120) ; rend la
    /// réponse SDP.
    pub(crate) async fn screen_offer(
        &self,
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
    ) -> Result<SessionDescription, ErrorCode> {
        self.screen.offer(who, local_ip, sdp).await
    }

    /// Candidat ICE du client pour sa session `screen`.
    pub(crate) async fn screen_candidate(
        &self,
        who: Participant,
        candidate: IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        self.screen.candidate(who, candidate).await
    }

    /// Nouveau plafond de débit d'un partage (F125), appliqué à chaud.
    pub(crate) fn set_share_bitrate(&self, cap: VideoBitrate) {
        self.screen.set_bitrate(cap);
    }

    /// Offre SDP du client ; `local_ip` est l'adresse du serveur vue par lui.
    pub(crate) async fn offer(
        &self,
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
    ) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Offer {
            who,
            local_ip,
            sdp,
            reply,
        })
        .await
    }

    /// Réponse SDP du client à une renégociation.
    pub(crate) async fn answer(
        &self,
        who: Participant,
        sdp: SessionDescription,
    ) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Answer { who, sdp, reply })
            .await
    }

    /// Candidat ICE du client.
    pub(crate) async fn candidate(
        &self,
        who: Participant,
        candidate: IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Candidate {
            who,
            candidate,
            reply,
        })
        .await
    }

    /// Début ou fin de parole (F25).
    pub(crate) async fn speaking(
        &self,
        who: Participant,
        state: SpeakingState,
    ) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Speaking { who, state, reply })
            .await
    }

    /// Présences et partages actuels, pour `welcome`.
    pub(crate) async fn snapshot(&self) -> Result<VoiceSnapshot, VoiceClosed> {
        let (reply, response) = oneshot::channel();
        let command = Command::Snapshot { reply };
        self.commands.send(command).await.map_err(|_| VoiceClosed)?;
        response.await.map_err(|_| VoiceClosed)
    }

    /// Présences actuelles.
    pub(crate) async fn states(&self) -> Result<Vec<VoiceState>, VoiceClosed> {
        Ok(self.snapshot().await?.states)
    }

    /// Canal vocal de la session de `who`, s'il y est.
    pub(crate) async fn seat_of(&self, who: Participant) -> Result<Option<ChannelId>, ErrorCode> {
        let (reply, response) = oneshot::channel();
        let command = Command::SeatOf { who, reply };
        self.commands
            .send(command)
            .await
            .map_err(|_| crate::net::internal(VoiceClosed))?;
        response
            .await
            .map_err(|_| crate::net::internal(VoiceClosed))
    }

    /// Geste d'un admin, déjà autorisé (F108, F110, F111).
    pub(crate) async fn moderate(&self, order: Moderation) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Moderate { order, reply })
            .await
    }

    /// Demande sur les partages, droits déjà vérifiés (F118, F120, F124).
    pub(crate) async fn share(&self, order: ShareOrder) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Share { order, reply }).await
    }

    async fn seat(&self, change: SeatChange) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Seat { change, reply }).await
    }

    async fn request(&self, command: impl FnOnce(Reply) -> Command) -> Result<(), ErrorCode> {
        let (reply, response) = oneshot::channel();
        self.commands
            .send(command(reply))
            .await
            .map_err(|_| crate::net::internal(VoiceClosed))?;
        response
            .await
            .map_err(|_| crate::net::internal(VoiceClosed))?
    }
}
