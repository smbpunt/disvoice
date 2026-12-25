//! Configuration of the synthetic `screen` sessions, like that of the
//! Disvoice client: H.264 108 (profile `42e01f`) and its RTX 109, Opus, the
//! mark of the views and the estimate of the link.

use disvoice_protocol::{
    H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE, TrackRole,
    VIEW_MARK_EXTENSION_ID, VIEW_MARK_EXTENSION_URI, VideoKind, VideoVersion, ViewMark,
};
use str0m::bwe::Bitrate;
use str0m::media::{Direction, MediaKind, Pt};
use str0m::rtp::{Extension, ExtensionSerializer, ExtensionValues};
use str0m::{Rtc, RtcConfig};

/// First estimate of the upstream link: that of the Disvoice client.
const INITIAL_ESTIMATE_KBPS: u64 = 6_000;

/// Configuration of a session.
pub(super) fn session() -> RtcConfig {
    let mut config = Rtc::builder()
        .clear_codecs()
        .enable_bwe(Some(Bitrate::kbps(INITIAL_ESTIMATE_KBPS)));
    config.codec_config().add_h264(
        Pt::from(H264_PAYLOAD_TYPE),
        Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
        true,
        H264_PROFILE_LEVEL_ID,
    );
    let extension = Extension::with_serializer(VIEW_MARK_EXTENSION_URI, MarkReader);
    config
        .enable_opus(true, false)
        .set_extension(VIEW_MARK_EXTENSION_ID, extension)
}

/// Role of the track that sends this version of this video.
pub(super) fn sending(kind: VideoKind, version: VideoVersion) -> TrackRole {
    match (kind, version) {
        (VideoKind::Share, VideoVersion::Full) => TrackRole::ShareFull,
        (VideoKind::Share, VideoVersion::Light) => TrackRole::ShareLight,
        (VideoKind::Webcam, VideoVersion::Full) => TrackRole::WebcamFull,
        (VideoKind::Webcam, VideoVersion::Light) => TrackRole::WebcamLight,
    }
}

/// Kind and direction of the line of this role.
pub(super) fn line(role: TrackRole) -> (MediaKind, Direction) {
    match role {
        TrackRole::ShareFull
        | TrackRole::ShareLight
        | TrackRole::WebcamFull
        | TrackRole::WebcamLight => (MediaKind::Video, Direction::SendOnly),
        TrackRole::ShareAudio => (MediaKind::Audio, Direction::SendOnly),
        TrackRole::View { .. } => (MediaKind::Video, Direction::RecvOnly),
        TrackRole::ViewAudio { .. } => (MediaKind::Audio, Direction::RecvOnly),
    }
}

/// Puts the mark of the view in the user values of what is received.
#[derive(Debug)]
struct MarkReader;

impl ExtensionSerializer for MarkReader {
    /// A sender has no mark to give.
    fn write_to(&self, _: &mut [u8], _: &ExtensionValues) -> usize {
        0
    }

    fn parse_value(&self, buffer: &[u8], values: &mut ExtensionValues) -> bool {
        let [mark] = buffer else { return false };
        values.user_values.set(ViewMark(*mark));
        true
    }

    fn is_video(&self) -> bool {
        true
    }

    fn is_audio(&self) -> bool {
        true
    }
}
