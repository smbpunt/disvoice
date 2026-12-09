//! État d'un partage émis et d'un partage regardé, logique pure : quand
//! encoder, quand forcer une image clé, quand décoder ce qui arrive et
//! quand redemander une image clé (F117, F120, F122). Le fil d'encodage et
//! la session `screen` appliquent ces décisions sans en prendre d'autres.

use std::time::{Duration, Instant};

use disvoice_protocol::{
    MediaSession, RequestId, ServerMessage, SessionDescription, ShareAudio, ShareStopReason,
    UserId, VideoBitrate,
};

/// Intervalle minimal entre deux demandes d'image clé d'un spectateur : le
/// serveur en fait autant de son côté (une toutes les 500 ms par partage).
const KEYFRAME_REQUEST_INTERVAL: Duration = Duration::from_millis(250);

/// Son annoncé par `start_share` (F122) : avec le son seulement si sa
/// capture a démarré ; sinon le partage part sans son, et tout le monde le
/// voit.
pub(crate) fn announced_audio(audio_started: bool) -> ShareAudio {
    if audio_started {
        ShareAudio::WithAudio
    } else {
        ShareAudio::Silent
    }
}

/// Ce que l'on fait d'une image capturée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FramePlan {
    /// Session pas encore établie : une écriture serait perdue.
    Skip,
    /// À encoder ; `keyframe` force une image clé.
    Encode { keyframe: bool },
}

/// Partage émis, vu du fil d'encodage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OutgoingShare {
    connected: bool,
    keyframe_wanted: bool,
}

impl Default for OutgoingShare {
    fn default() -> Self {
        Self {
            connected: false,
            keyframe_wanted: true,
        }
    }
}

impl OutgoingShare {
    /// État de la session `screen` : à chaque (ré)ouverture, le flux repart
    /// d'une image clé.
    pub(crate) fn set_connected(&mut self, connected: bool) {
        if connected && !self.connected {
            self.keyframe_wanted = true;
        }
        self.connected = connected;
    }

    /// Le serveur demande une image clé (PLI ou FIR).
    pub(crate) fn keyframe_requested(&mut self) {
        self.keyframe_wanted = true;
    }

    /// Que faire de l'image capturée suivante ?
    pub(crate) fn plan(&self) -> FramePlan {
        if self.connected {
            FramePlan::Encode {
                keyframe: self.keyframe_wanted,
            }
        } else {
            FramePlan::Skip
        }
    }

    /// Une image est partie ; une image clé satisfait la demande.
    pub(crate) fn sent(&mut self, keyframe: bool) {
        if keyframe {
            self.keyframe_wanted = false;
        }
    }

    /// Une image clé n'est pas partie (trop grosse, file pleine) : il en
    /// faut une autre.
    pub(crate) fn keyframe_lost(&mut self) {
        self.keyframe_wanted = true;
    }
}

/// Sort d'une image reçue par un spectateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameVerdict {
    /// À décoder.
    Decode,
    /// En attente d'une image clé : ignorée.
    Skip,
    /// Ignorée, et une image clé est à demander (PLI).
    SkipAndRequest,
}

/// Partage regardé, vu de la session `screen` : on ne décode qu'à partir
/// d'une image clé, et toute image non contiguë (paquets perdus) fait
/// attendre et redemander la suivante. Le son n'est joué qu'après la
/// première image clé, comme le serveur le relaie : une trame encore en
/// route du partage regardé avant ne prend pas le nom de celui-ci.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WatchGate {
    sharer: UserId,
    awaiting_keyframe: bool,
    started: bool,
    last_request: Option<Instant>,
}

impl WatchGate {
    /// On commence à regarder `sharer` : rien n'est décodé avant sa
    /// première image clé.
    pub(crate) fn new(sharer: UserId) -> Self {
        Self {
            sharer,
            awaiting_keyframe: true,
            started: false,
            last_request: None,
        }
    }

    /// Partageur regardé.
    pub(crate) fn sharer(&self) -> UserId {
        self.sharer
    }

    /// Le son du partage peut-il être joué ?
    pub(crate) fn audio_allowed(&self) -> bool {
        self.started
    }

    /// Image reçue à `now`. En attente d'une image clé, la première image
    /// qui n'en est pas une la fait demander tout de suite : celle que le
    /// serveur a demandée de lui-même a pu arriver avant que l'on regarde
    /// (bascule), et il ignore une demande en double (une toutes les 500 ms
    /// par partage).
    pub(crate) fn on_frame(
        &mut self,
        contiguous: bool,
        keyframe: bool,
        now: Instant,
    ) -> FrameVerdict {
        if keyframe {
            self.awaiting_keyframe = false;
            self.started = true;
            return FrameVerdict::Decode;
        }
        if !contiguous {
            self.awaiting_keyframe = true;
        }
        if !self.awaiting_keyframe {
            return FrameVerdict::Decode;
        }
        self.request(now)
    }

    /// Une réponse SDP vient d'être appliquée : `true` s'il faut demander
    /// une image clé maintenant. Le serveur relaie sur une piste nouvelle
    /// dès sa réponse, et str0m jette ce qui arrive sur une piste qu'il ne
    /// connaît pas encore : l'image clé demandée par le serveur a pu s'y
    /// perdre.
    pub(crate) fn answered(&mut self, now: Instant) -> bool {
        self.awaiting_keyframe && self.request(now) == FrameVerdict::SkipAndRequest
    }

    /// Une image n'a pas pu être décodée (erreur, file du décodeur
    /// pleine) : on attend la prochaine image clé ; `true` s'il faut la
    /// demander maintenant.
    pub(crate) fn lost(&mut self, now: Instant) -> bool {
        self.awaiting_keyframe = true;
        self.request(now) == FrameVerdict::SkipAndRequest
    }

    fn request(&mut self, now: Instant) -> FrameVerdict {
        let due = self
            .last_request
            .is_none_or(|last| now.saturating_duration_since(last) >= KEYFRAME_REQUEST_INTERVAL);
        if due {
            self.last_request = Some(now);
            FrameVerdict::SkipAndRequest
        } else {
            FrameVerdict::Skip
        }
    }
}

/// Message du serveur qui concerne la chaîne de partage d'une session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScreenSignal {
    /// Réponse à l'offre de la session `screen`.
    Answer(SessionDescription),
    /// Le serveur a refusé l'offre en attente (erreur liée à sa requête).
    OfferRefused,
    /// Nouveau plafond de débit des partages (F125).
    Cap(VideoBitrate),
    /// Notre propre partage est arrêté (par nous, un admin, le droit du
    /// canal ou un départ du vocal, F124).
    OwnShareEnded(ShareStopReason),
    /// Le partage que l'on regarde est arrêté.
    WatchedShareEnded,
}

/// Ce que la chaîne sait quand un message arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SignalContext {
    /// Utilisateur de la session.
    pub(crate) me: UserId,
    /// Partage regardé.
    pub(crate) watched: Option<UserId>,
    /// Requête de l'offre qui attend sa réponse, si l'appelant l'a donnée.
    pub(crate) offer: Option<RequestId>,
}

impl SignalContext {
    fn share_stopped(&self, user: UserId, reason: ShareStopReason) -> Option<ScreenSignal> {
        if user == self.me {
            Some(ScreenSignal::OwnShareEnded(reason))
        } else if Some(user) == self.watched {
            Some(ScreenSignal::WatchedShareEnded)
        } else {
            None
        }
    }

    fn error(&self, request: Option<RequestId>) -> Option<ScreenSignal> {
        (request.is_some() && request == self.offer).then_some(ScreenSignal::OfferRefused)
    }
}

impl ScreenSignal {
    /// Extrait ce qui concerne la chaîne de partage. Le serveur ne fait
    /// jamais d'offre dans la session `screen` ni n'y envoie de candidat
    /// (ICE-lite) ; la voix a sa session.
    pub(crate) fn from_message(message: &ServerMessage, context: &SignalContext) -> Option<Self> {
        match message {
            ServerMessage::SdpAnswer { session, sdp } => match session {
                MediaSession::Screen => Some(Self::Answer(sdp.clone())),
                MediaSession::Voice => None,
            },
            ServerMessage::ShareBitrateChanged { max_bitrate } => Some(Self::Cap(*max_bitrate)),
            ServerMessage::ShareStopped {
                user_id, reason, ..
            } => context.share_stopped(*user_id, *reason),
            ServerMessage::Error { request_id, .. } => context.error(*request_id),
            ServerMessage::SdpOffer { .. }
            | ServerMessage::IceCandidate { .. }
            | ServerMessage::VoiceTrack { .. }
            | ServerMessage::Hello { .. }
            | ServerMessage::Welcome { .. }
            | ServerMessage::Ack { .. }
            | ServerMessage::Disconnected { .. }
            | ServerMessage::UserConnected { .. }
            | ServerMessage::UserDisconnected { .. }
            | ServerMessage::RoleChanged { .. }
            | ServerMessage::ServerRenamed { .. }
            | ServerMessage::ServerAccessChanged { .. }
            | ServerMessage::DefaultBitrateChanged { .. }
            | ServerMessage::LayoutChanged { .. }
            | ServerMessage::ViewRefreshed { .. }
            | ServerMessage::VoiceJoined { .. }
            | ServerMessage::VoiceLeft { .. }
            | ServerMessage::SelfVoiceChanged { .. }
            | ServerMessage::SpeakingChanged { .. }
            | ServerMessage::MessageCreated { .. }
            | ServerMessage::MessageEdited { .. }
            | ServerMessage::MessageDeleted { .. }
            | ServerMessage::History { .. }
            | ServerMessage::ReactionChanged { .. }
            | ServerMessage::ReactionCleared { .. }
            | ServerMessage::Reactors { .. }
            | ServerMessage::MessagePinned { .. }
            | ServerMessage::MessageUnpinned { .. }
            | ServerMessage::Pins { .. }
            | ServerMessage::SearchResults { .. }
            | ServerMessage::Config { .. }
            | ServerMessage::ConfigPlan { .. }
            | ServerMessage::ConfigApplied { .. }
            | ServerMessage::ServerMuteChanged { .. }
            | ServerMessage::VoiceMoved { .. }
            | ServerMessage::ShareStarted { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests;
