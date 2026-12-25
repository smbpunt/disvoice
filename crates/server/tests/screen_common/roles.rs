//! Roles of the lines of a `screen` session, as its offer names them.

use disvoice_protocol::{MediaId, OfferedTrack, TrackRole, VideoKind, VideoSlot, VideoVersion};
use str0m::media::{Direction, MediaKind, Mid};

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

/// Role of a new line: the first one free among those of its kind and its
/// direction.
pub(super) fn next_role(
    tracks: &[(Mid, TrackRole)],
    kind: MediaKind,
    direction: Direction,
) -> TrackRole {
    let mut roles: Vec<TrackRole> = match (kind, direction) {
        (MediaKind::Video, Direction::RecvOnly) => (0..19)
            .map(|index| TrackRole::View { slot: slot(index) })
            .collect(),
        (MediaKind::Audio, Direction::RecvOnly) => (0..3)
            .map(|index| TrackRole::ViewAudio { slot: slot(index) })
            .collect(),
        (MediaKind::Video, _) => vec![
            TrackRole::ShareFull,
            TrackRole::ShareLight,
            TrackRole::WebcamFull,
            TrackRole::WebcamLight,
        ],
        (MediaKind::Audio, _) => vec![TrackRole::ShareAudio],
    };
    roles.retain(|role| tracks.iter().all(|(_, taken)| taken != role));
    roles[0]
}

pub(super) fn slot(index: u64) -> VideoSlot {
    VideoSlot::new(index).unwrap()
}

/// These lines as an offer names them.
pub(super) fn offered(tracks: &[(Mid, TrackRole)]) -> Vec<OfferedTrack> {
    let track = |(mid, role): &(Mid, TrackRole)| OfferedTrack {
        mid: MediaId::new(mid.to_string()).unwrap(),
        role: *role,
    };
    tracks.iter().map(track).collect()
}
