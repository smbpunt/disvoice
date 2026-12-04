//! État d'un partage émis et d'un partage regardé, logique pure : quand
//! encoder, quand forcer une image clé, quand décoder ce qui arrive et
//! quand redemander une image clé (F117, F120, F122). Le fil d'encodage et
//! la session `screen` appliquent ces décisions sans en prendre d'autres.

use std::time::{Duration, Instant};

use disvoice_protocol::{
    MediaSession, ServerMessage, SessionDescription, ShareAudio, ShareStopReason, UserId,
    VideoBitrate,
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
/// attendre et redemander la suivante.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WatchGate {
    sharer: UserId,
    awaiting_keyframe: bool,
    last_request: Option<Instant>,
}

impl WatchGate {
    /// On commence à regarder `sharer` : rien n'est décodé avant sa
    /// première image clé, que le serveur demande de lui-même.
    pub(crate) fn new(sharer: UserId) -> Self {
        Self {
            sharer,
            awaiting_keyframe: true,
            last_request: None,
        }
    }

    /// Partageur regardé.
    pub(crate) fn sharer(&self) -> UserId {
        self.sharer
    }

    /// Image reçue à `now`.
    pub(crate) fn on_frame(
        &mut self,
        contiguous: bool,
        keyframe: bool,
        now: Instant,
    ) -> FrameVerdict {
        if keyframe {
            self.awaiting_keyframe = false;
            return FrameVerdict::Decode;
        }
        if !contiguous {
            self.awaiting_keyframe = true;
        }
        if !self.awaiting_keyframe {
            return FrameVerdict::Decode;
        }
        // À l'arrivée, c'est le serveur qui demande l'image clé : elle compte
        // comme notre première demande. Si elle se perd (bascule pendant
        // qu'elle était en route), on redemande après l'intervalle.
        if contiguous && self.last_request.is_none() {
            self.last_request = Some(now);
            return FrameVerdict::Skip;
        }
        self.request(now)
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
    /// Nouveau plafond de débit des partages (F125).
    Cap(VideoBitrate),
    /// Notre propre partage est arrêté (par nous, un admin, le droit du
    /// canal ou un départ du vocal, F124).
    OwnShareEnded(ShareStopReason),
    /// Le partage que l'on regarde est arrêté.
    WatchedShareEnded,
}

impl ScreenSignal {
    /// Extrait ce qui concerne la chaîne de partage de `me`, qui regarde
    /// `watched`.
    pub(crate) fn from_message(
        message: &ServerMessage,
        me: UserId,
        watched: Option<UserId>,
    ) -> Option<Self> {
        match message {
            ServerMessage::SdpAnswer {
                session: MediaSession::Screen,
                sdp,
            } => Some(Self::Answer(sdp.clone())),
            ServerMessage::ShareBitrateChanged { max_bitrate } => Some(Self::Cap(*max_bitrate)),
            ServerMessage::ShareStopped {
                user_id, reason, ..
            } => {
                if *user_id == me {
                    Some(Self::OwnShareEnded(*reason))
                } else if Some(*user_id) == watched {
                    Some(Self::WatchedShareEnded)
                } else {
                    None
                }
            }
            // Le serveur ne fait jamais d'offre dans la session `screen` ni
            // n'y envoie de candidat (ICE-lite) ; la voix a sa session.
            ServerMessage::SdpAnswer {
                session: MediaSession::Voice,
                ..
            }
            | ServerMessage::SdpOffer { .. }
            | ServerMessage::IceCandidate { .. }
            | ServerMessage::VoiceTrack { .. }
            | ServerMessage::Hello { .. }
            | ServerMessage::Welcome { .. }
            | ServerMessage::Ack { .. }
            | ServerMessage::Error { .. }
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
            | ServerMessage::SpeakingChanged { .. }
            | ServerMessage::MessageCreated { .. }
            | ServerMessage::MessageEdited { .. }
            | ServerMessage::MessageDeleted { .. }
            | ServerMessage::History { .. }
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
mod tests {
    use disvoice_protocol::ChannelId;

    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    #[test]
    fn audio_is_announced_only_if_its_capture_started() {
        assert_eq!(announced_audio(true), ShareAudio::WithAudio);
        assert_eq!(announced_audio(false), ShareAudio::Silent);
    }

    #[test]
    fn the_sharer_starts_and_restarts_on_keyframes() {
        let mut share = OutgoingShare::default();
        // Rien avant la session établie : str0m perdrait l'écriture.
        assert_eq!(share.plan(), FramePlan::Skip);
        share.set_connected(true);
        assert_eq!(share.plan(), FramePlan::Encode { keyframe: true });
        // Une image non clé ne satisfait pas la demande.
        share.sent(false);
        assert_eq!(share.plan(), FramePlan::Encode { keyframe: true });
        share.sent(true);
        assert_eq!(share.plan(), FramePlan::Encode { keyframe: false });
        share.keyframe_requested();
        assert_eq!(share.plan(), FramePlan::Encode { keyframe: true });
        share.sent(true);
        share.keyframe_lost();
        assert_eq!(share.plan(), FramePlan::Encode { keyframe: true });
        share.sent(true);
        // Session perdue puis rouverte : le flux repart de zéro.
        share.set_connected(false);
        assert_eq!(share.plan(), FramePlan::Skip);
        share.set_connected(true);
        assert_eq!(share.plan(), FramePlan::Encode { keyframe: true });
    }

    #[test]
    fn the_viewer_decodes_from_a_keyframe_and_asks_again_after_a_loss() {
        let start = Instant::now();
        let mut gate = WatchGate::new(user(2));
        assert_eq!(gate.sharer(), user(2));
        // Avant la première image clé : ignorées, sans demande (le serveur
        // l'a déjà faite).
        assert_eq!(gate.on_frame(true, false, start), FrameVerdict::Skip);
        // Image clé du serveur perdue en route : redemandée après
        // l'intervalle.
        let missed = start + KEYFRAME_REQUEST_INTERVAL;
        assert_eq!(
            gate.on_frame(true, false, missed),
            FrameVerdict::SkipAndRequest
        );
        assert_eq!(gate.on_frame(true, true, missed), FrameVerdict::Decode);
        assert_eq!(gate.on_frame(true, false, missed), FrameVerdict::Decode);
        // Paquets perdus : PLI, puis attente de l'image clé.
        let lost = missed + KEYFRAME_REQUEST_INTERVAL;
        assert_eq!(
            gate.on_frame(false, false, lost),
            FrameVerdict::SkipAndRequest
        );
        assert_eq!(gate.on_frame(true, false, lost), FrameVerdict::Skip);
        // La demande est répétée si l'image clé tarde, pas plus d'une fois
        // par intervalle.
        let later = lost + KEYFRAME_REQUEST_INTERVAL;
        assert_eq!(
            gate.on_frame(true, false, later),
            FrameVerdict::SkipAndRequest
        );
        assert_eq!(gate.on_frame(true, true, later), FrameVerdict::Decode);
        // Erreur de décodage : même chose.
        let broken = later + Duration::from_millis(1);
        assert!(!gate.lost(broken));
        assert_eq!(gate.on_frame(true, false, broken), FrameVerdict::Skip);
        assert!(gate.lost(broken + KEYFRAME_REQUEST_INTERVAL));
    }

    #[test]
    fn screen_signals_are_told_apart() {
        let stopped = |id, reason| ServerMessage::ShareStopped {
            user_id: user(id),
            channel_id: ChannelId::new(1).unwrap(),
            reason,
        };
        let admin = stopped(1, ShareStopReason::StoppedByAdmin);
        assert_eq!(
            ScreenSignal::from_message(&admin, user(1), None),
            Some(ScreenSignal::OwnShareEnded(ShareStopReason::StoppedByAdmin))
        );
        let other = stopped(2, ShareStopReason::LeftVoice);
        assert_eq!(
            ScreenSignal::from_message(&other, user(1), Some(user(2))),
            Some(ScreenSignal::WatchedShareEnded)
        );
        assert_eq!(
            ScreenSignal::from_message(&other, user(1), Some(user(3))),
            None
        );
        let sdp = SessionDescription::new("v=0").unwrap();
        let screen = ServerMessage::SdpAnswer {
            session: MediaSession::Screen,
            sdp: sdp.clone(),
        };
        assert_eq!(
            ScreenSignal::from_message(&screen, user(1), None),
            Some(ScreenSignal::Answer(sdp.clone()))
        );
        let voice = ServerMessage::SdpAnswer {
            session: MediaSession::Voice,
            sdp,
        };
        assert_eq!(ScreenSignal::from_message(&voice, user(1), None), None);
        let cap = ServerMessage::ShareBitrateChanged {
            max_bitrate: VideoBitrate::DEFAULT,
        };
        assert_eq!(
            ScreenSignal::from_message(&cap, user(1), None),
            Some(ScreenSignal::Cap(VideoBitrate::DEFAULT))
        );
        let unrelated = ServerMessage::UserDisconnected { user_id: user(2) };
        assert_eq!(
            ScreenSignal::from_message(&unrelated, user(1), Some(user(2))),
            None
        );
    }
}
