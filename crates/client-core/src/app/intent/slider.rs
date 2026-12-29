//! Sliders, and the place clicked on their bar.

use disvoice_protocol::{ChannelId, PlaybackMedia, UserId};

use crate::servers::ServerId;

/// Slider setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slider {
    /// Voice activation threshold (F20).
    Threshold,
    /// Microphone gain (F23).
    Gain,
    /// Local volume of a user of the displayed server (F24).
    UserVolume(UserId),
    /// Volume of the interface sounds (F60).
    CueVolume,
    /// Volume of the call bar's voices, applied on top of the volume
    /// of each user (F182).
    VoiceVolume,
    /// My own volume of the music of the voice channels (F526): that of a video
    /// is in the player of YouTube.
    PlaybackVolume,
    /// One that holds for everyone.
    Shared(SharedSlider),
    /// Volume of the watched share of this person (F123, F463).
    ShareVolume(UserId),
}

/// Slider of the playback of a voice channel that holds for everyone: nothing
/// is applied nor saved here, the value is sent once released (F528).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SharedSlider {
    /// Position in the music, or in the video, that plays (F523).
    Position(ServerId, ChannelId, PlaybackMedia),
}

/// Point of a slider bar where one clicks or drags: offset
/// from its left edge and length of the bar, in whole points. The
/// offset may go out of the bar (dragging beyond an edge); the
/// length is never zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TrackPoint {
    offset: i32,
    length: u32,
}

impl TrackPoint {
    /// Point at `offset` from the left edge of a bar `length` long;
    /// `None` for a bar of zero length.
    pub fn new(offset: i32, length: u32) -> Option<Self> {
        (length > 0).then_some(Self { offset, length })
    }

    /// Place on the bar, from 0 (left edge) to 1 (right edge), bounded.
    pub(crate) fn fraction(self) -> f32 {
        // Points of a window: far from the precision limits of an f64.
        let fraction = f64::from(self.offset) / f64::from(self.length);
        fraction.clamp(0.0, 1.0) as f32
    }
}
