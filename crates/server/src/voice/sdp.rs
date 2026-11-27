//! Lecture et contrôle des descriptions SDP reçues des clients, et pont
//! entre la table des pistes et l'API de négociation de str0m.

use disvoice_protocol::{ErrorCode, UserId};
use str0m::change::{SdpAnswer, SdpApi, SdpOffer};
use str0m::media::{Direction, MediaKind, Mid};

use super::tracks::OfferBuilder;

/// Une offre client ne décrit que de l'audio : ni vidéo ni canal de
/// données, que le relais ne transporte pas.
pub(crate) fn parse_offer(sdp: &str) -> Result<SdpOffer, ErrorCode> {
    let only_audio = sdp
        .lines()
        .filter(|line| line.starts_with("m="))
        .all(|line| line.starts_with("m=audio "));
    if !only_audio {
        return Err(ErrorCode::InvalidState);
    }
    SdpOffer::from_sdp_string(sdp).map_err(|_| ErrorCode::MalformedMessage)
}

/// Réponse du client à une offre du serveur.
pub(crate) fn parse_answer(sdp: &str) -> Result<SdpAnswer, ErrorCode> {
    SdpAnswer::from_sdp_string(sdp).map_err(|_| ErrorCode::MalformedMessage)
}

/// Changements d'une offre du serveur : une piste audio en envoi par
/// locuteur, étiquetée de son identifiant.
pub(crate) struct SdpChanges<'a>(pub(crate) SdpApi<'a>);

impl OfferBuilder for SdpChanges<'_> {
    fn add_track(&mut self, source: UserId) -> Mid {
        let stream = Some(format!("user-{source}"));
        self.0
            .add_media(MediaKind::Audio, Direction::SendOnly, stream, None, None)
    }

    fn stop_track(&mut self, mid: Mid) {
        self.0.stop_media(mid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_and_data_channels_are_refused() {
        let video = "v=0\r\nm=audio 9 UDP/TLS/RTP/SAVPF 111\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\n";
        assert_eq!(parse_offer(video).unwrap_err(), ErrorCode::InvalidState);
        let data = "v=0\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n";
        assert_eq!(parse_offer(data).unwrap_err(), ErrorCode::InvalidState);
    }

    #[test]
    fn garbage_is_malformed() {
        assert_eq!(
            parse_offer("m=audio n'importe quoi").unwrap_err(),
            ErrorCode::MalformedMessage
        );
        assert_eq!(
            parse_answer("pas du SDP").unwrap_err(),
            ErrorCode::MalformedMessage
        );
    }
}
