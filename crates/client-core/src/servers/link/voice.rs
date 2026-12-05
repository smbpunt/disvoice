//! Session vocale d'une connexion : ouverte, établie, ou en attente d'être
//! rouverte après une perte (fermeture par le serveur, ICE tombé).

use disvoice_protocol::{ChannelId, SelfVoice};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::servers::events::VoiceStatus;
use crate::voice::{IncomingFrame, VoiceSession};

/// Échecs consécutifs de la session vocale, connexion vivante, à partir
/// desquels l'audio est jugé injoignable.
const UNREACHABLE_AFTER: u32 = 3;

/// Après `failures` échecs consécutifs, l'audio est-il jugé injoignable ?
pub(super) fn is_unreachable(failures: u32) -> bool {
    failures >= UNREACHABLE_AFTER
}

/// État annoncé après le `failures`-ième échec consécutif de la session.
pub(super) fn lost_status(channel: ChannelId, failures: u32) -> VoiceStatus {
    if is_unreachable(failures) {
        VoiceStatus::Unreachable(channel)
    } else {
        VoiceStatus::Interrupted(channel)
    }
}

/// Où en est le vocal sur ce serveur.
pub(super) enum VoiceLeg {
    /// Hors du vocal.
    Idle,
    /// Session WebRTC ouverte vers `channel`.
    Live(LiveSession),
    /// Session perdue : `channel` sera rejoint de nouveau à `until`.
    Waiting { channel: ChannelId, until: Instant },
}

/// Session WebRTC en cours.
pub(super) struct LiveSession {
    pub(super) channel: ChannelId,
    pub(super) session: VoiceSession,
    state: watch::Receiver<bool>,
    /// ICE et DTLS établis : l'audio passe.
    pub(super) connected: bool,
}

/// Ce qui arrive au vocal.
pub(super) enum LegEvent {
    /// Trame d'un autre participant.
    Frame(IncomingFrame),
    /// La session vient d'être établie.
    Connected(ChannelId),
    /// La session s'est fermée.
    Ended,
    /// L'attente est finie : rejoindre ce canal.
    RejoinDue(ChannelId),
}

/// Place de l'utilisateur dans le vocal, vue par le serveur : distingue un
/// `voice_left` provoqué par notre propre requête (`join_voice` fait
/// d'abord quitter l'ancienne place, même dans le même canal) d'un retrait
/// décidé par le serveur. L'`ack` de la requête peut arriver avant ce
/// `voice_left` : il ne suffit pas à les distinguer. Garde aussi le
/// dernier état micro/casque que le serveur a annoncé pour nous (F140).
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Seat {
    /// Canal où l'on est assis et notre état micro/casque connu du serveur.
    place: Option<(ChannelId, SelfVoice)>,
    expected_departures: u32,
}

impl Seat {
    /// Place d'après `welcome`.
    pub(super) fn new(place: Option<(ChannelId, SelfVoice)>) -> Self {
        Self {
            place,
            expected_departures: 0,
        }
    }

    /// On envoie `join_voice` ou `leave_voice` : si l'on est assis, le
    /// serveur annoncera notre départ.
    pub(super) fn will_move(&mut self) {
        if self.place.is_some() {
            self.expected_departures += 1;
        }
    }

    /// Notre état micro/casque tel que le serveur l'a annoncé en dernier ;
    /// `None` si l'on n'est pas assis.
    pub(super) fn known_self_voice(&self) -> Option<SelfVoice> {
        self.place.map(|(_, state)| state)
    }

    /// `voice_joined` nous concernant.
    pub(super) fn joined(&mut self, channel: ChannelId, state: SelfVoice) {
        self.place = Some((channel, state));
    }

    /// `self_voice_changed` nous concernant : ignoré si l'on n'est plus
    /// assis (annonce d'une place déjà quittée).
    pub(super) fn self_voice_changed(&mut self, state: SelfVoice) {
        if let Some((_, known)) = self.place.as_mut() {
            *known = state;
        }
    }

    /// `voice_left` nous concernant ; `true` si c'est le serveur qui nous a
    /// retirés.
    pub(super) fn left(&mut self) -> bool {
        self.place = None;
        if self.expected_departures > 0 {
            self.expected_departures -= 1;
            false
        } else {
            true
        }
    }
}

impl LiveSession {
    pub(super) fn new(channel: ChannelId, session: VoiceSession) -> Self {
        let state = session.connection_state();
        Self {
            channel,
            session,
            state,
            connected: false,
        }
    }
}

impl VoiceLeg {
    /// Prochain événement du vocal ; ne se termine jamais hors du vocal.
    pub(super) async fn next_event(&mut self) -> LegEvent {
        match self {
            Self::Idle => std::future::pending().await,
            Self::Waiting { channel, until } => {
                tokio::time::sleep_until(*until).await;
                LegEvent::RejoinDue(*channel)
            }
            Self::Live(live) => {
                let channel = live.channel;
                tokio::select! {
                    frame = live.session.next_frame() => match frame {
                        Some(frame) => LegEvent::Frame(frame),
                        None => LegEvent::Ended,
                    },
                    up = live.state.wait_for(|connected| *connected), if !live.connected => {
                        match up {
                            Ok(_) => LegEvent::Connected(channel),
                            Err(_) => LegEvent::Ended,
                        }
                    }
                }
            }
        }
    }

    /// Session établie, à qui donner les trames à émettre.
    pub(super) fn connected_session(&self) -> Option<&VoiceSession> {
        match self {
            Self::Live(live) if live.connected => Some(&live.session),
            Self::Live(_) | Self::Idle | Self::Waiting { .. } => None,
        }
    }

    /// Session ouverte, établie ou non (pour la signalisation).
    pub(super) fn session(&self) -> Option<&VoiceSession> {
        match self {
            Self::Live(live) => Some(&live.session),
            Self::Idle | Self::Waiting { .. } => None,
        }
    }

    /// Canal visé par la session ouverte ou en attente.
    pub(super) fn channel(&self) -> Option<ChannelId> {
        match self {
            Self::Idle => None,
            Self::Live(live) => Some(live.channel),
            Self::Waiting { channel, .. } => Some(*channel),
        }
    }

    /// Note que la session est établie.
    pub(super) fn mark_connected(&mut self) {
        if let Self::Live(live) = self {
            live.connected = true;
        }
    }

    /// Ferme la session éventuelle et remplace l'état par `next`.
    pub(super) async fn replace(&mut self, next: VoiceLeg) {
        if let Self::Live(live) = std::mem::replace(self, next) {
            live.session.close().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: u64) -> ChannelId {
        ChannelId::new(id).unwrap()
    }

    #[test]
    fn own_moves_are_not_removals() {
        let mut seat = Seat::new(None);
        seat.will_move();
        seat.joined(channel(1), SelfVoice::Open);
        // Rejoindre le même canal : le serveur annonce d'abord le départ.
        seat.will_move();
        assert!(!seat.left());
        seat.joined(channel(1), SelfVoice::Open);
        // Puis le canal est supprimé : retrait décidé par le serveur.
        assert!(seat.left());
    }

    #[test]
    fn repeated_failures_make_audio_unreachable() {
        let salon = channel(1);
        assert_eq!(lost_status(salon, 1), VoiceStatus::Interrupted(salon));
        assert_eq!(lost_status(salon, 2), VoiceStatus::Interrupted(salon));
        assert_eq!(lost_status(salon, 3), VoiceStatus::Unreachable(salon));
        assert_eq!(lost_status(salon, 10), VoiceStatus::Unreachable(salon));
        assert!(!is_unreachable(0) && is_unreachable(UNREACHABLE_AFTER));
    }

    #[test]
    fn seat_from_welcome_counts_the_next_move() {
        let mut seat = Seat::new(Some((channel(2), SelfVoice::Muted)));
        seat.will_move();
        assert!(!seat.left());
        assert_eq!(seat, Seat::new(None));
    }
}
