//! Reading and checking of the SDP descriptions received from clients, and bridge
//! between the track table and the str0m negotiation API.
//!
//! Accepted content (pure logic): the `voice` session describes only
//! audio; the `screen` session video and audio lines whose roles, given by
//! the client, go with their kind and direction (`roles`), video in H.264
//! without B frames (payload type 108, profile `42e01f`, and its RTX 109),
//! audio in Opus. Anything else answers `invalid_state`.

mod roles;

use disvoice_protocol::{
    ErrorCode, H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE, MAX_SCREEN_TRACKS,
    OfferedTracks,
};
use str0m::change::{SdpAnswer, SdpApi, SdpOffer};
use str0m::media::{Direction, MediaKind, Mid};

use super::tracks::OfferBuilder;
use roles::roles_allowed;

/// Offer of the client for their `voice` session, content checked.
pub(crate) fn parse_voice_offer(sdp: &str) -> Result<SdpOffer, ErrorCode> {
    let audio_only = sections(sdp).iter().all(|section| section.kind == "audio");
    parse_offer(audio_only, sdp)
}

/// Offer of the client for their `screen` session, content and roles
/// checked.
pub(crate) fn parse_screen_offer(sdp: &str, tracks: &OfferedTracks) -> Result<SdpOffer, ErrorCode> {
    let sections = sections(sdp);
    let allowed = screen_content_allowed(&sections) && roles_allowed(&sections, tracks.as_slice());
    parse_offer(allowed, sdp)
}

fn parse_offer(allowed: bool, sdp: &str) -> Result<SdpOffer, ErrorCode> {
    if !allowed {
        return Err(ErrorCode::InvalidState);
    }
    SdpOffer::from_sdp_string(sdp).map_err(|_| ErrorCode::MalformedMessage)
}

/// Response of the client to a server offer.
pub(crate) fn parse_answer(sdp: &str) -> Result<SdpAnswer, ErrorCode> {
    SdpAnswer::from_sdp_string(sdp).map_err(|_| ErrorCode::MalformedMessage)
}

/// An `m=` section: kind, formats and attributes.
struct Section<'a> {
    kind: &'a str,
    formats: Vec<&'a str>,
    attributes: Vec<&'a str>,
}

impl Section<'_> {
    /// Declared direction (`sendrecv` by default, RFC 4566).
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

    /// Media identifier (`a=mid`).
    fn mid(&self) -> Option<&str> {
        self.attributes
            .iter()
            .find_map(|attribute| attribute.strip_prefix("mid:"))
    }

    /// Value of `a=<name>:<pt> <value>` for this payload type.
    fn format_attribute(&self, name: &str, pt: &str) -> Option<&str> {
        self.attributes.iter().find_map(|attribute| {
            let rest = attribute.strip_prefix(name)?.strip_prefix(':')?;
            let (format, value) = rest.split_once(' ')?;
            (format == pt).then_some(value.trim())
        })
    }
}

/// `m=` sections of an SDP, in order.
fn sections(sdp: &str) -> Vec<Section<'_>> {
    let mut sections: Vec<Section<'_>> = Vec::new();
    for line in sdp.lines().map(str::trim_end) {
        if let Some(media) = line.strip_prefix("m=") {
            let mut fields = media.split(' ');
            let kind = fields.next().unwrap_or_default();
            // Port then protocol, then the formats.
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

/// `screen` session: few enough lines, with the allowed codecs. The roles
/// judge the direction of the active ones.
fn screen_content_allowed(sections: &[Section<'_>]) -> bool {
    sections.len() <= MAX_SCREEN_TRACKS
        && sections.iter().all(|section| match section.kind {
            "video" => video_formats_allowed(section),
            "audio" => audio_formats_allowed(section),
            _ => false,
        })
}

/// Video: the only allowed H.264 payload type, and possibly its RTX.
fn video_formats_allowed(section: &Section<'_>) -> bool {
    let h264 = H264_PAYLOAD_TYPE.to_string();
    let rtx = H264_RTX_PAYLOAD_TYPE.to_string();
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

/// `fmtp` parameters of H.264: profile `42e01f` and packetization mode 1.
fn h264_parameters_allowed(parameters: &str) -> bool {
    let profile = format!("{H264_PROFILE_LEVEL_ID:06x}");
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

/// Audio: Opus only.
fn audio_formats_allowed(section: &Section<'_>) -> bool {
    !section.formats.is_empty()
        && section.formats.iter().all(|format| {
            section
                .format_attribute("rtpmap", format)
                .is_some_and(|value| value.to_ascii_lowercase().starts_with("opus/48000"))
        })
}

/// Label of the lines of the server (`a=msid`). It names nobody: a line carries
/// one voice after another, and only `voice_track` says whose it is.
/// Repeated on each line, it stays short: with a long identifier in it, an offer
/// of `MAX_LINES` would not fit in `MAX_SDP_CHARS`.
const STREAM_LABEL: &str = "audio";

/// Changes of a server offer: its audio sending lines.
pub(crate) struct SdpChanges<'a>(pub(crate) SdpApi<'a>);

impl OfferBuilder for SdpChanges<'_> {
    fn add_line(&mut self) -> Mid {
        let label = Some(STREAM_LABEL.to_owned());
        self.0
            .add_media(MediaKind::Audio, Direction::SendOnly, label, None, None)
    }

    fn reopen_line(&mut self, mid: Mid) {
        self.0.set_direction(mid, Direction::SendOnly);
    }

    // Not `stop_media`: a stopped line can never be reopened.
    fn rest_line(&mut self, mid: Mid) {
        self.0.set_direction(mid, Direction::Inactive);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use disvoice_protocol::{MediaId, OfferedTrack, SessionDescription, TrackRole, VideoSlot};
    use str0m::Rtc;
    use str0m::media::Pt;

    use super::*;

    /// Offer of a str0m client set up like that of Disvoice: H.264 108
    /// (`42e01f`) and its RTX 109, Opus.
    fn client_offer(media: &[(MediaKind, Direction)], profile: u32) -> String {
        let mut config = Rtc::builder().clear_codecs();
        config.codec_config().add_h264(
            Pt::from(H264_PAYLOAD_TYPE),
            Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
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

    /// The role that goes with each active line of this offer.
    fn roles(sdp: &str) -> OfferedTracks {
        let slot = VideoSlot::FIRST;
        let tracks = sections(sdp).into_iter().filter_map(|section| {
            let role = match (section.kind, section.direction()) {
                ("video", "recvonly") => TrackRole::View { slot },
                ("audio", "recvonly") => TrackRole::ViewAudio { slot },
                (_, "inactive") => return None,
                ("audio", _) => TrackRole::ShareAudio,
                _ => TrackRole::ShareFull,
            };
            let mid = MediaId::new(section.mid().unwrap_or("0")).unwrap();
            Some(OfferedTrack { mid, role })
        });
        OfferedTracks::new(tracks.collect()).unwrap()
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
        assert_eq!(parse_voice_offer(video).map(|_| ()), refused);
        let data = "v=0\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n";
        assert_eq!(parse_voice_offer(data).map(|_| ()), refused);
        let sharer = client_offer(&SHARER, H264_PROFILE_LEVEL_ID);
        assert_eq!(parse_voice_offer(&sharer).map(|_| ()), refused);
    }

    #[test]
    fn screen_session_accepts_the_disvoice_client_offers() {
        for media in [&SHARER[..], &ALL[..], &ALL[2..]] {
            let offer = client_offer(media, H264_PROFILE_LEVEL_ID);
            assert!(
                parse_screen_offer(&offer, &roles(&offer)).is_ok(),
                "{offer}"
            );
        }
    }

    #[test]
    fn screen_session_refuses_other_shapes_and_codecs() {
        let refused = |offer: &str| {
            parse_screen_offer(offer, &roles(offer)).map(|_| ()) == Err(ErrorCode::InvalidState)
        };
        // Other H.264 profile (High, with B frames).
        assert!(refused(&client_offer(&SHARER, 0x64_00_1f)));
        // Two sending videos.
        let twice = [
            (MediaKind::Video, Direction::SendOnly),
            (MediaKind::Video, Direction::SendOnly),
        ];
        assert!(refused(&client_offer(&twice, H264_PROFILE_LEVEL_ID)));
        // Sending and receiving on the same track.
        assert!(refused(&client_offer(
            &[(MediaKind::Video, Direction::SendRecv)],
            H264_PROFILE_LEVEL_ID
        )));
        // Other video codec, data channel.
        let vp8 = "v=0\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\na=sendonly\r\n\
                   a=rtpmap:96 VP8/90000\r\n";
        assert!(refused(vp8));
        let data = "v=0\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n";
        assert!(refused(data));
        // Audio other than Opus.
        let pcmu = "v=0\r\nm=audio 9 UDP/TLS/RTP/SAVPF 0\r\na=sendonly\r\n\
                    a=rtpmap:0 PCMU/8000\r\n";
        assert!(refused(pcmu));
    }

    /// F461: the largest session (all one can send and all the slots) has 27
    /// lines; it fits in the bounds of the protocol. One more is refused.
    #[test]
    fn a_screen_session_has_at_most_27_lines() {
        let slot = |index| VideoSlot::new(index).unwrap();
        let sent = [
            (MediaKind::Video, TrackRole::ShareFull),
            (MediaKind::Video, TrackRole::ShareLight),
            (MediaKind::Audio, TrackRole::ShareAudio),
            (MediaKind::Video, TrackRole::WebcamFull),
            (MediaKind::Video, TrackRole::WebcamLight),
        ];
        let sent = sent.map(|(kind, role)| (kind, Direction::SendOnly, role));
        let pictures = (0..19).map(|index| {
            let role = TrackRole::View { slot: slot(index) };
            (MediaKind::Video, Direction::RecvOnly, role)
        });
        let sounds = (0..3).map(|index| {
            let role = TrackRole::ViewAudio { slot: slot(index) };
            (MediaKind::Audio, Direction::RecvOnly, role)
        });
        let lines: Vec<_> = sent.into_iter().chain(pictures).chain(sounds).collect();
        let mut media: Vec<_> = lines
            .iter()
            .map(|(kind, direction, _)| (*kind, *direction))
            .collect();
        let offer = client_offer(&media, H264_PROFILE_LEVEL_ID);
        SessionDescription::new(offer.clone()).unwrap();
        let mids: Vec<String> = sections(&offer)
            .iter()
            .map(|section| section.mid().unwrap().to_owned())
            .collect();
        assert_eq!(mids.len(), MAX_SCREEN_TRACKS);
        let tracks = mids.iter().zip(&lines).map(|(mid, (_, _, role))| {
            let mid = MediaId::new(mid.as_str()).unwrap();
            OfferedTrack { mid, role: *role }
        });
        let tracks = OfferedTracks::new(tracks.collect()).unwrap();
        assert!(parse_screen_offer(&offer, &tracks).is_ok());
        media.push((MediaKind::Audio, Direction::Inactive));
        let offer = client_offer(&media, H264_PROFILE_LEVEL_ID);
        let refused = parse_screen_offer(&offer, &tracks).map(|_| ());
        assert_eq!(refused, Err(ErrorCode::InvalidState));
    }

    /// The client says what its lines carry; it is not believed when the SDP
    /// says otherwise.
    #[test]
    fn roles_that_do_not_fit_the_offer_are_refused() {
        let sharer = client_offer(&SHARER, H264_PROFILE_LEVEL_ID);
        let viewer = client_offer(&ALL[2..], H264_PROFILE_LEVEL_ID);
        let refused = |offer: &str, tracks: &OfferedTracks| {
            parse_screen_offer(offer, tracks).map(|_| ()) == Err(ErrorCode::InvalidState)
        };
        let nothing = OfferedTracks::new(Vec::new()).unwrap();
        assert!(refused(&sharer, &nothing));
        let mids = |offer: &str| -> Vec<MediaId> {
            let tracks = roles(offer);
            tracks.as_slice().iter().map(|t| t.mid.clone()).collect()
        };
        let swapped = |offer: &str, other: &OfferedTracks| {
            let others = other.as_slice().iter();
            let tracks = mids(offer).into_iter().zip(others);
            let tracks = tracks.map(|(mid, track)| OfferedTrack {
                mid,
                role: track.role,
            });
            OfferedTracks::new(tracks.collect()).unwrap()
        };
        assert!(refused(&sharer, &swapped(&sharer, &roles(&viewer))));
        assert!(refused(&viewer, &swapped(&viewer, &roles(&sharer))));
        assert!(!refused(&viewer, &swapped(&viewer, &roles(&viewer))));
    }

    #[test]
    fn garbage_is_malformed() {
        assert_eq!(
            parse_voice_offer("m=audio n'importe quoi")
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
