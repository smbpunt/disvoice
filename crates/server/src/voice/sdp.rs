//! Lecture et contrôle des descriptions SDP reçues des clients, et pont
//! entre la table des pistes et l'API de négociation de str0m.
//!
//! Contenu accepté (logique pure) : la session `voice` ne décrit que de
//! l'audio ; la session `screen` au plus une piste par (genre, sens) parmi
//! vidéo et audio en envoi ou en réception, la vidéo en H.264 sans images
//! B (type de charge 108, profil `42e01f`, et son RTX 109), l'audio en
//! Opus. Le reste répond `invalid_state`.

use disvoice_protocol::{ErrorCode, MediaSession, UserId};
use str0m::change::{SdpAnswer, SdpApi, SdpOffer};
use str0m::media::{Direction, MediaKind, Mid};

use super::tracks::OfferBuilder;

/// Type de charge H.264 de la session `screen`.
pub(crate) const H264_PT: u8 = 108;

/// Type de charge du RTX de la vidéo.
pub(crate) const H264_RTX_PT: u8 = 109;

/// Profil H.264 accepté : Constrained Baseline 3.1, sans images B.
pub(crate) const H264_PROFILE: u32 = 0x42_e0_1f;

/// Lignes `m=` au plus dans la session `screen` : vidéo et audio, en envoi
/// et en réception.
const MAX_SCREEN_SECTIONS: usize = 4;

/// Offre du client pour cette session, contenu contrôlé.
pub(crate) fn parse_offer(session: MediaSession, sdp: &str) -> Result<SdpOffer, ErrorCode> {
    check_content(session, sdp)?;
    SdpOffer::from_sdp_string(sdp).map_err(|_| ErrorCode::MalformedMessage)
}

/// Réponse du client à une offre du serveur.
pub(crate) fn parse_answer(sdp: &str) -> Result<SdpAnswer, ErrorCode> {
    SdpAnswer::from_sdp_string(sdp).map_err(|_| ErrorCode::MalformedMessage)
}

/// Le contenu de l'offre est-il permis dans cette session ?
fn check_content(session: MediaSession, sdp: &str) -> Result<(), ErrorCode> {
    let sections = sections(sdp);
    let allowed = match session {
        MediaSession::Voice => sections.iter().all(|section| section.kind == "audio"),
        MediaSession::Screen => screen_content_allowed(&sections),
    };
    if allowed {
        Ok(())
    } else {
        Err(ErrorCode::InvalidState)
    }
}

/// Une section `m=` : genre, formats et attributs.
struct Section<'a> {
    kind: &'a str,
    formats: Vec<&'a str>,
    attributes: Vec<&'a str>,
}

impl Section<'_> {
    /// Sens déclaré (`sendrecv` par défaut, RFC 4566).
    fn direction(&self) -> &str {
        self.attributes
            .iter()
            .copied()
            .find(|attribute| {
                matches!(
                    *attribute,
                    "sendonly" | "recvonly" | "sendrecv" | "inactive"
                )
            })
            .unwrap_or("sendrecv")
    }

    /// Valeur de `a=<name>:<pt> <valeur>` pour ce type de charge.
    fn format_attribute(&self, name: &str, pt: &str) -> Option<&str> {
        self.attributes.iter().find_map(|attribute| {
            let rest = attribute.strip_prefix(name)?.strip_prefix(':')?;
            let (format, value) = rest.split_once(' ')?;
            (format == pt).then_some(value.trim())
        })
    }
}

/// Sections `m=` d'un SDP, dans l'ordre.
fn sections(sdp: &str) -> Vec<Section<'_>> {
    let mut sections: Vec<Section<'_>> = Vec::new();
    for line in sdp.lines().map(str::trim_end) {
        if let Some(media) = line.strip_prefix("m=") {
            let mut fields = media.split(' ');
            let kind = fields.next().unwrap_or_default();
            // Port puis protocole, puis les formats.
            let formats = fields.skip(2).filter(|format| !format.is_empty()).collect();
            sections.push(Section {
                kind,
                formats,
                attributes: Vec::new(),
            });
        } else if let (Some(attribute), Some(section)) =
            (line.strip_prefix("a="), sections.last_mut())
        {
            section.attributes.push(attribute);
        }
    }
    sections
}

/// Session `screen` : au plus une piste active par (genre, sens), en envoi
/// ou en réception seule, aux codecs permis.
fn screen_content_allowed(sections: &[Section<'_>]) -> bool {
    if sections.len() > MAX_SCREEN_SECTIONS {
        return false;
    }
    let mut seen: Vec<(&str, &str)> = Vec::new();
    for section in sections {
        let direction = section.direction();
        let codecs = match section.kind {
            "video" => video_formats_allowed(section),
            "audio" => audio_formats_allowed(section),
            _ => false,
        };
        let shape = match direction {
            "sendonly" | "recvonly" => {
                let duplicate = seen.contains(&(section.kind, direction));
                seen.push((section.kind, direction));
                !duplicate
            }
            // Piste arrêtée d'une renégociation.
            "inactive" => true,
            _ => false,
        };
        if !codecs || !shape {
            return false;
        }
    }
    true
}

/// Vidéo : le seul type de charge H.264 permis, et éventuellement son RTX.
fn video_formats_allowed(section: &Section<'_>) -> bool {
    let h264 = H264_PT.to_string();
    let rtx = H264_RTX_PT.to_string();
    let only_known = section
        .formats
        .iter()
        .all(|format| *format == h264 || *format == rtx);
    let has_h264 = section.formats.contains(&h264.as_str());
    let codec = section
        .format_attribute("rtpmap", &h264)
        .is_some_and(|value| value.eq_ignore_ascii_case("H264/90000"));
    let profile = section
        .format_attribute("fmtp", &h264)
        .is_some_and(h264_parameters_allowed);
    let rtx_ok = !section.formats.contains(&rtx.as_str())
        || section
            .format_attribute("rtpmap", &rtx)
            .is_some_and(|value| value.eq_ignore_ascii_case("rtx/90000"));
    only_known && has_h264 && codec && profile && rtx_ok
}

/// Paramètres `fmtp` du H.264 : profil `42e01f` et mode de paquétisation 1.
fn h264_parameters_allowed(parameters: &str) -> bool {
    let profile = format!("{H264_PROFILE:06x}");
    let mut profile_ok = false;
    let mut mode_ok = false;
    for parameter in parameters.split(';').map(str::trim) {
        match parameter.split_once('=') {
            Some((name, value)) if name.eq_ignore_ascii_case("profile-level-id") => {
                profile_ok = value.eq_ignore_ascii_case(&profile);
            }
            Some((name, value)) if name.eq_ignore_ascii_case("packetization-mode") => {
                mode_ok = value == "1";
            }
            _ => {}
        }
    }
    profile_ok && mode_ok
}

/// Audio : de l'Opus seulement.
fn audio_formats_allowed(section: &Section<'_>) -> bool {
    !section.formats.is_empty()
        && section.formats.iter().all(|format| {
            section
                .format_attribute("rtpmap", format)
                .is_some_and(|value| value.to_ascii_lowercase().starts_with("opus/48000"))
        })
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
    use std::time::Instant;

    use str0m::Rtc;
    use str0m::media::Pt;

    use super::*;

    /// Offre d'un client str0m réglé comme celui de Disvoice : H.264 108
    /// (`42e01f`) et son RTX 109, Opus.
    fn client_offer(media: &[(MediaKind, Direction)], profile: u32) -> String {
        let mut config = Rtc::builder().clear_codecs();
        config.codec_config().add_h264(
            Pt::from(H264_PT),
            Some(Pt::from(H264_RTX_PT)),
            true,
            profile,
        );
        let mut rtc = config.enable_opus(true, false).build(Instant::now());
        let mut changes = rtc.sdp_api();
        for (kind, direction) in media {
            changes.add_media(*kind, *direction, None, None, None);
        }
        changes.apply().unwrap().0.to_sdp_string()
    }

    const SHARER: [(MediaKind, Direction); 2] = [
        (MediaKind::Video, Direction::SendOnly),
        (MediaKind::Audio, Direction::SendOnly),
    ];

    const ALL: [(MediaKind, Direction); 4] = [
        (MediaKind::Video, Direction::SendOnly),
        (MediaKind::Audio, Direction::SendOnly),
        (MediaKind::Video, Direction::RecvOnly),
        (MediaKind::Audio, Direction::RecvOnly),
    ];

    #[test]
    fn video_and_data_channels_are_refused_in_the_voice_session() {
        let video = "v=0\r\nm=audio 9 UDP/TLS/RTP/SAVPF 111\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\n";
        let refused = Err(ErrorCode::InvalidState);
        assert_eq!(parse_offer(MediaSession::Voice, video).map(|_| ()), refused);
        let data = "v=0\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n";
        assert_eq!(parse_offer(MediaSession::Voice, data).map(|_| ()), refused);
        let sharer = client_offer(&SHARER, H264_PROFILE);
        assert_eq!(
            parse_offer(MediaSession::Voice, &sharer).map(|_| ()),
            refused
        );
    }

    #[test]
    fn screen_session_accepts_the_disvoice_client_offers() {
        for media in [&SHARER[..], &ALL[..], &ALL[2..]] {
            let offer = client_offer(media, H264_PROFILE);
            assert!(parse_offer(MediaSession::Screen, &offer).is_ok(), "{offer}");
        }
    }

    #[test]
    fn screen_session_refuses_other_shapes_and_codecs() {
        let refused = |offer: &str| {
            parse_offer(MediaSession::Screen, offer).map(|_| ()) == Err(ErrorCode::InvalidState)
        };
        // Autre profil H.264 (High, avec images B).
        assert!(refused(&client_offer(&SHARER, 0x64_00_1f)));
        // Deux vidéos en envoi.
        let twice = [
            (MediaKind::Video, Direction::SendOnly),
            (MediaKind::Video, Direction::SendOnly),
        ];
        assert!(refused(&client_offer(&twice, H264_PROFILE)));
        // Envoi et réception sur la même piste.
        assert!(refused(&client_offer(
            &[(MediaKind::Video, Direction::SendRecv)],
            H264_PROFILE
        )));
        // Cinq lignes.
        let mut five = ALL.to_vec();
        five.push((MediaKind::Audio, Direction::Inactive));
        assert!(refused(&client_offer(&five, H264_PROFILE)));
        // Autre codec vidéo, canal de données.
        let vp8 = "v=0\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\na=sendonly\r\n\
                   a=rtpmap:96 VP8/90000\r\n";
        assert!(refused(vp8));
        let data = "v=0\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n";
        assert!(refused(data));
        // Audio autre qu'Opus.
        let pcmu = "v=0\r\nm=audio 9 UDP/TLS/RTP/SAVPF 0\r\na=sendonly\r\n\
                    a=rtpmap:0 PCMU/8000\r\n";
        assert!(refused(pcmu));
    }

    #[test]
    fn garbage_is_malformed() {
        assert_eq!(
            parse_offer(MediaSession::Voice, "m=audio n'importe quoi")
                .map(|_| ())
                .unwrap_err(),
            ErrorCode::MalformedMessage
        );
        assert_eq!(
            parse_answer("pas du SDP").map(|_| ()).unwrap_err(),
            ErrorCode::MalformedMessage
        );
    }
}
