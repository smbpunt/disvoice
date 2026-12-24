//! Roles of the lines of a `screen` session, as its offer names them.

use disvoice_protocol::{MediaId, OfferedTrack, TrackRole, VideoSlot};
use str0m::media::{Direction, MediaKind, Mid};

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

fn slot(index: u64) -> VideoSlot {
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
