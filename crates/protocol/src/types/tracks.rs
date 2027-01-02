//! Tracks of the WebRTC sessions: whose sound a track of the `voice` session
//! carries and, for the `screen` session, what each active line of an SDP
//! offer carries, said by the client instead of guessed from the kind and
//! the direction of the line.

use serde::{Deserialize, Serialize};

use crate::constants::MAX_SCREEN_TRACKS;
use crate::error::ValidationError;
use crate::types::ids::UserId;
use crate::types::lists::{BoundedList, ListRule};
use crate::types::text::MediaId;
use crate::types::views::VideoSlot;

/// Whose sound a track of the `voice` session carries, in `voice_track`. In
/// JSON, the field `source`, and `user_id` for a member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum TrackSource {
    /// Voice of a member.
    Member {
        /// Who speaks.
        user_id: UserId,
    },
    /// Music of the channel (F544): nobody's voice.
    Music,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// What a track of the `screen` session carries. In JSON, the field `role`,
/// and `slot` for a reception.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum TrackRole {
    /// Full version of one's share, sent.
    ShareFull,
    /// Light version of one's share, sent.
    ShareLight,
    /// Sound of one's share, sent.
    ShareAudio,
    /// Full version of one's webcam, sent.
    WebcamFull,
    /// Light version of one's webcam, sent.
    WebcamLight,
    /// Picture of the video of this slot, received.
    View {
        /// Slot.
        slot: VideoSlot,
    },
    /// Sound of the share of this slot, received.
    ViewAudio {
        /// Slot, among those of the shares.
        slot: VideoSlot,
    },
}

/// An active line of an SDP offer and its role. In JSON:
/// `{"mid":"0","role":"share_full"}` or
/// `{"mid":"3","role":"view","slot":0}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferedTrack {
    /// Media identifier of the line (`a=mid`).
    pub mid: MediaId,
    /// What it carries.
    #[serde(flatten)]
    pub role: TrackRole,
}

/// Rule for the tracks of an offer: at most `MAX_SCREEN_TRACKS`. Their
/// agreement with the SDP is judged by the server, which answers
/// `invalid_state`.
#[derive(Debug)]
pub enum OfferedTracksRule {}
impl ListRule for OfferedTracksRule {
    type Item = OfferedTrack;
    const FIELD: &'static str = "tracks";
    const MIN: usize = 0;
    const MAX: usize = MAX_SCREEN_TRACKS;
    fn check(_: &[OfferedTrack]) -> Result<(), ValidationError> {
        Ok(())
    }
}

/// Roles of an offer, one per active line.
pub type OfferedTracks = BoundedList<OfferedTracksRule>;

/// Session targeted by an offer of the client. In JSON, the field
/// `session`, and `tracks` for the `screen` session only: a voice session
/// has nothing to say about its tracks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "session", rename_all = "snake_case")]
pub enum OfferSession {
    /// Voice session.
    Voice,
    /// `screen` session.
    Screen {
        /// Role of each active line of the SDP.
        tracks: OfferedTracks,
    },
}
