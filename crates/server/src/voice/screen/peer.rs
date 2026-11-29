//! Session `screen` d'un participant, autour d'un `Link` str0m : H.264 (un
//! seul type de charge et son RTX) et Opus. Le partageur y envoie sa vidéo
//! et son son ; le spectateur y propose une piste vidéo et une piste audio
//! en réception, dont le serveur change la source sans renégocier. Toutes
//! les offres viennent du client.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{ErrorCode, MediaSession, SessionDescription};
use str0m::config::CryptoProvider;
use str0m::media::{Direction, KeyframeRequestKind, MediaData, MediaKind, Mid, Pt};
use str0m::{Event, Rtc};
use tokio::net::UdpSocket;

use crate::throttle::{Throttle, ThrottlePolicy};
use crate::voice::link::Link;
use crate::voice::peer::MAX_FRAME_BYTES;
use crate::voice::sdp::{H264_PROFILE, H264_PT, H264_RTX_PT, parse_offer};

/// Ce que la session rend à la tâche de l'écran.
#[derive(Debug)]
pub(crate) enum PeerEvent {
    /// Session établie (ICE et DTLS) : elle peut recevoir.
    Connected,
    /// Image reçue du partageur.
    Video(MediaData),
    /// Trame de son reçue du partageur, de taille et de cadence admises.
    Audio(MediaData),
    /// Le spectateur demande une image clé (PLI ou FIR).
    KeyframeRequest,
}

/// Pistes négociées, par genre et par sens (vu du serveur).
#[derive(Debug, Default, Clone, Copy)]
struct Tracks {
    video_in: Option<Mid>,
    audio_in: Option<Mid>,
    video_out: Option<Mid>,
    audio_out: Option<Mid>,
}

impl Tracks {
    /// Retient la première piste de chaque (genre, sens).
    fn assign(&mut self, kind: MediaKind, direction: Direction, mid: Mid) {
        let slot = match (kind, direction) {
            (MediaKind::Video, Direction::RecvOnly) => &mut self.video_in,
            (MediaKind::Audio, Direction::RecvOnly) => &mut self.audio_in,
            (MediaKind::Video, Direction::SendOnly) => &mut self.video_out,
            (MediaKind::Audio, Direction::SendOnly) => &mut self.audio_out,
            // Le contenu de l'offre a été contrôlé : rien d'autre n'arrive.
            _ => return,
        };
        slot.get_or_insert(mid);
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
            Pt::from(H264_PT),
            Some(Pt::from(H264_RTX_PT)),
            true,
            H264_PROFILE,
        );
        let config = config.enable_opus(true, false);
        let mut peer = Self {
            link: Link::open(config, crypto, candidate, now)?,
            serial,
            tracks: Tracks::default(),
            connected: false,
            audio: Throttle::new(ThrottlePolicy::MEDIA, now),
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
        self.connected && self.tracks.video_out.is_some()
    }

    /// Peut-elle recevoir du son ?
    pub(crate) fn receives_audio(&self) -> bool {
        self.connected && self.tracks.audio_out.is_some()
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
            Event::Connected => {
                *connected = true;
                events.push(PeerEvent::Connected);
            }
            Event::MediaAdded(added) => tracks.assign(added.kind, added.direction, added.mid),
            Event::MediaData(data) if Some(data.mid) == tracks.video_in => {
                events.push(PeerEvent::Video(data));
            }
            Event::MediaData(data)
                if Some(data.mid) == tracks.audio_in
                    && admits_audio(data.data.len())
                    && audio.try_admit(data.network_time) =>
            {
                events.push(PeerEvent::Audio(data));
            }
            Event::KeyframeRequest(request) if Some(request.mid) == tracks.video_out => {
                events.push(PeerEvent::KeyframeRequest);
            }
            // Statistiques, trames sur une autre piste… : ignorées.
            _ => {}
        });
    }

    /// Relaie une image d'un partage sur la piste vidéo de réception, sans
    /// la copier (la charge utile est partagée).
    pub(crate) fn write_video(&mut self, frame: &MediaData) {
        self.write(self.tracks.video_out, frame);
    }

    /// Relaie le son d'un partage sur la piste audio de réception.
    pub(crate) fn write_audio(&mut self, frame: &MediaData) {
        self.write(self.tracks.audio_out, frame);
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
        let (true, Some(mid)) = (self.connected, self.tracks.video_in) else {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_audio_is_bounded_like_voice() {
        assert!(admits_audio(320));
        assert!(!admits_audio(MAX_FRAME_BYTES + 1));
    }

    #[test]
    fn first_track_of_each_kind_and_direction_is_kept() {
        let mut tracks = Tracks::default();
        tracks.assign(MediaKind::Video, Direction::RecvOnly, Mid::from("0"));
        tracks.assign(MediaKind::Video, Direction::RecvOnly, Mid::from("9"));
        tracks.assign(MediaKind::Audio, Direction::SendOnly, Mid::from("3"));
        tracks.assign(MediaKind::Audio, Direction::SendRecv, Mid::from("4"));
        assert_eq!(tracks.video_in, Some(Mid::from("0")));
        assert_eq!(tracks.audio_out, Some(Mid::from("3")));
        assert_eq!(tracks.audio_in, None);
        assert_eq!(tracks.video_out, None);
    }
}
