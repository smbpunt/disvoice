//! Session `screen` d'un participant, autour d'un `Link` str0m : H.264 (un
//! seul type de charge et son RTX) et Opus. Le partageur y envoie sa vidéo
//! et son son ; le spectateur y propose une piste vidéo et une piste audio
//! en réception, dont le serveur change la source sans renégocier. Toutes
//! les offres viennent du client ; une renégociation peut ajouter une piste
//! ou en changer le sens (`MediaChanged`), et les pistes suivent.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{
    ErrorCode, H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE, MediaSession,
    SessionDescription,
};
use str0m::config::CryptoProvider;
use str0m::media::{Direction, KeyframeRequestKind, MediaData, MediaKind, Mid, Pt};
use str0m::{Event, Rtc};
use tokio::net::UdpSocket;

use crate::throttle::{Throttle, ThrottlePolicy};
use crate::voice::link::Link;
use crate::voice::peer::MAX_FRAME_BYTES;
use crate::voice::sdp::parse_offer;

/// Ce que la session rend à la tâche de l'écran.
#[derive(Debug)]
pub(crate) enum PeerEvent {
    /// La session vient de devenir capable de recevoir l'image : établie
    /// (ICE et DTLS) avec sa piste vidéo de réception, ou piste ajoutée
    /// par une renégociation d'une session déjà établie.
    VideoReady,
    /// La session vient de devenir capable de recevoir l'image du
    /// partageur (établie ou rouverte, avec sa piste vidéo d'envoi).
    SharerReady,
    /// Image reçue du partageur.
    Video(MediaData),
    /// Trame de son reçue du partageur, de taille et de cadence admises.
    Audio(MediaData),
    /// Le spectateur demande une image clé (PLI ou FIR).
    KeyframeRequest,
}

/// Lignes `m=` négociées au plus : la session `screen` en accepte 4, et
/// une renégociation n'en retire jamais.
const MAX_TRACKS: usize = 4;

/// Une ligne `m=` négociée.
#[derive(Debug, Clone, Copy)]
struct Line {
    mid: Mid,
    kind: MediaKind,
    /// Sens courant, vu du serveur.
    direction: Direction,
}

/// Pistes négociées, dans l'ordre de leur ajout.
#[derive(Debug, Default, Clone)]
struct Tracks {
    lines: Vec<Line>,
}

impl Tracks {
    /// Une piste est ajoutée (au-delà de `MAX_TRACKS`, ignorée).
    fn added(&mut self, kind: MediaKind, direction: Direction, mid: Mid) {
        if self.lines.len() < MAX_TRACKS && self.lines.iter().all(|line| line.mid != mid) {
            self.lines.push(Line {
                mid,
                kind,
                direction,
            });
        }
    }

    /// Une renégociation a changé le sens d'une piste.
    fn changed(&mut self, mid: Mid, direction: Direction) {
        if let Some(line) = self.lines.iter_mut().find(|line| line.mid == mid) {
            line.direction = direction;
        }
    }

    /// Première piste de ce genre et de ce sens.
    fn find(&self, kind: MediaKind, direction: Direction) -> Option<Mid> {
        self.lines
            .iter()
            .find(|line| line.kind == kind && line.direction == direction)
            .map(|line| line.mid)
    }

    /// Piste vidéo reçue du partageur.
    fn video_in(&self) -> Option<Mid> {
        self.find(MediaKind::Video, Direction::RecvOnly)
    }

    /// Piste audio reçue du partageur.
    fn audio_in(&self) -> Option<Mid> {
        self.find(MediaKind::Audio, Direction::RecvOnly)
    }

    /// Piste vidéo envoyée au spectateur.
    fn video_out(&self) -> Option<Mid> {
        self.find(MediaKind::Video, Direction::SendOnly)
    }

    /// Piste audio envoyée au spectateur.
    fn audio_out(&self) -> Option<Mid> {
        self.find(MediaKind::Audio, Direction::SendOnly)
    }
}

/// Ce que la session peut faire de l'image, selon sa connexion et ses
/// pistes : la recevoir (spectateur), l'envoyer (partageur).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Readiness {
    video_out: bool,
    video_in: bool,
}

impl Readiness {
    fn of(connected: bool, tracks: &Tracks) -> Self {
        Self {
            video_out: connected && tracks.video_out().is_some(),
            video_in: connected && tracks.video_in().is_some(),
        }
    }

    /// Rend les événements de ce qui vient de devenir possible.
    fn push_changes(self, after: Self, events: &mut Vec<PeerEvent>) {
        if after.video_out && !self.video_out {
            events.push(PeerEvent::VideoReady);
        }
        if after.video_in && !self.video_in {
            events.push(PeerEvent::SharerReady);
        }
    }
}

/// Une trame de son du partage est-elle à relayer ? D'une taille d'Opus
/// valide, et dans la cadence de l'audio.
fn admits_audio(length: usize) -> bool {
    length <= MAX_FRAME_BYTES
}

/// Session `screen` d'un participant.
pub(crate) struct ScreenPeer {
    link: Link,
    /// Session WebSocket qui l'a ouverte (place dans le vocal).
    serial: u64,
    tracks: Tracks,
    connected: bool,
    /// Cadence du son du partage reçu.
    audio: Throttle,
    /// Empreinte DTLS de l'offre qui l'a ouverte : une offre d'une autre
    /// empreinte vient d'une nouvelle session du client.
    remote_fingerprint: Option<String>,
}

impl ScreenPeer {
    /// Ouvre la session sur l'offre du client ; rend la réponse.
    /// `candidate` : adresse du port UDP vue par le client.
    pub(crate) fn open(
        crypto: &Arc<CryptoProvider>,
        candidate: SocketAddr,
        serial: u64,
        offer: &str,
        now: Instant,
    ) -> Result<(Self, SessionDescription), ErrorCode> {
        let mut config = Rtc::builder().clear_codecs();
        config.codec_config().add_h264(
            Pt::from(H264_PAYLOAD_TYPE),
            Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
            true,
            H264_PROFILE_LEVEL_ID,
        );
        let config = config.enable_opus(true, false);
        let mut peer = Self {
            link: Link::open(config, crypto, candidate, now)?,
            serial,
            tracks: Tracks::default(),
            connected: false,
            audio: Throttle::new(ThrottlePolicy::MEDIA, now),
            remote_fingerprint: dtls_fingerprint(offer).map(str::to_owned),
        };
        let answer = peer.accept_offer(offer)?;
        Ok((peer, answer))
    }

    /// Accepte une offre du client (initiale ou renégociation) ; rend la
    /// réponse.
    pub(crate) fn accept_offer(&mut self, sdp: &str) -> Result<SessionDescription, ErrorCode> {
        let offer = parse_offer(MediaSession::Screen, sdp)?;
        let answer = self
            .link
            .rtc()
            .sdp_api()
            .accept_offer(offer)
            .map_err(|_| ErrorCode::InvalidState)?;
        SessionDescription::new(answer.to_sdp_string()).map_err(crate::net::internal)
    }

    /// L'offre vient-elle d'une autre session du client (nouvelle empreinte
    /// DTLS) ? Le client rouvre sa session après une perte que le serveur
    /// n'a pas encore vue : l'ancienne est alors à remplacer, une
    /// renégociation n'y suffirait pas.
    pub(crate) fn is_from_another_session(&self, offer: &str) -> bool {
        dtls_fingerprint(offer) != self.remote_fingerprint.as_deref()
    }

    /// Session WebSocket qui a ouvert la session.
    pub(crate) fn serial(&self) -> u64 {
        self.serial
    }

    /// Session str0m partagée avec la boucle de la tâche.
    pub(crate) fn link(&mut self) -> &mut Link {
        &mut self.link
    }

    /// Prochaine échéance de la session.
    pub(crate) fn deadline(&self) -> Instant {
        self.link.deadline()
    }

    /// La session est-elle encore utilisable ?
    pub(crate) fn is_alive(&self) -> bool {
        self.link.is_alive()
    }

    /// Peut-elle recevoir de la vidéo ? (Une écriture avant la connexion
    /// serait perdue.)
    pub(crate) fn receives_video(&self) -> bool {
        self.is_up() && self.tracks.video_out().is_some()
    }

    /// Peut-elle recevoir du son ?
    pub(crate) fn receives_audio(&self) -> bool {
        self.is_up() && self.tracks.audio_out().is_some()
    }

    /// Établie et pas perdue.
    fn is_up(&self) -> bool {
        self.connected && self.is_alive()
    }

    /// Vide les sorties de la session : envoie ses datagrammes et rend ses
    /// événements, jusqu'à la prochaine échéance.
    pub(crate) fn poll(&mut self, socket: &UdpSocket, events: &mut Vec<PeerEvent>) {
        let Self {
            link,
            tracks,
            connected,
            audio,
            ..
        } = self;
        link.poll(socket, |event| match event {
            // La session est vivante pendant `poll` : l'état ne dépend que
            // de la connexion et des pistes. Les événements « prête »
            // précèdent les trames qui suivent.
            Event::Connected => {
                let before = Readiness::of(*connected, tracks);
                *connected = true;
                before.push_changes(Readiness::of(true, tracks), events);
            }
            Event::MediaAdded(added) => {
                let before = Readiness::of(*connected, tracks);
                tracks.added(added.kind, added.direction, added.mid);
                before.push_changes(Readiness::of(*connected, tracks), events);
            }
            Event::MediaChanged(changed) => {
                let before = Readiness::of(*connected, tracks);
                tracks.changed(changed.mid, changed.direction);
                before.push_changes(Readiness::of(*connected, tracks), events);
            }
            Event::MediaData(data) if Some(data.mid) == tracks.video_in() => {
                events.push(PeerEvent::Video(data));
            }
            Event::MediaData(data)
                if Some(data.mid) == tracks.audio_in()
                    && admits_audio(data.data.len())
                    && audio.try_admit(data.network_time) =>
            {
                events.push(PeerEvent::Audio(data));
            }
            Event::KeyframeRequest(request) if Some(request.mid) == tracks.video_out() => {
                events.push(PeerEvent::KeyframeRequest);
            }
            // Statistiques, trames sur une autre piste… : ignorées.
            _ => {}
        });
    }

    /// Relaie une image d'un partage sur la piste vidéo de réception, sans
    /// la copier (la charge utile est partagée).
    pub(crate) fn write_video(&mut self, frame: &MediaData) {
        self.write(self.tracks.video_out(), frame);
    }

    /// Relaie le son d'un partage sur la piste audio de réception.
    pub(crate) fn write_audio(&mut self, frame: &MediaData) {
        self.write(self.tracks.audio_out(), frame);
    }

    fn write(&mut self, mid: Option<Mid>, frame: &MediaData) {
        let Some(mid) = mid else {
            return;
        };
        let Some(writer) = self.link.rtc().writer(mid) else {
            return;
        };
        let Some(pt) = writer.match_params(frame.params) else {
            return;
        };
        let payload = Arc::clone(&frame.data);
        if let Err(error) = writer.write(pt, frame.network_time, frame.time, payload) {
            tracing::debug!("relais vers la piste {mid} impossible : {error}");
        }
    }

    /// Demande une image clé au partageur (PLI) ; `false` si sa session ne
    /// le permet pas encore.
    pub(crate) fn request_keyframe(&mut self) -> bool {
        let (true, Some(mid)) = (self.is_up(), self.tracks.video_in()) else {
            return false;
        };
        self.link.rtc().writer(mid).is_some_and(|mut writer| {
            writer
                .request_keyframe(None, KeyframeRequestKind::Pli)
                .is_ok()
        })
    }

    /// Ferme la session.
    pub(crate) fn close(&mut self) {
        self.link.close();
    }
}

/// Empreinte DTLS d'une offre SDP (ligne `a=fingerprint:`).
fn dtls_fingerprint(sdp: &str) -> Option<&str> {
    sdp.lines()
        .find_map(|line| line.trim_end().strip_prefix("a=fingerprint:"))
}

#[cfg(test)]
mod tests;
