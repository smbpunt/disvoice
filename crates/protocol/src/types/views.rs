//! Videos a viewer receives (F461, F468, F487): the complete list of their
//! views, what the server serves of it, and the versions wanted from a
//! sender.

use serde::{Deserialize, Serialize};

use crate::constants::{MAX_SHARES_PER_CHANNEL, MAX_VIDEO_VIEWS};
use crate::error::ValidationError;
use crate::known::Named;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::ids::UserId;
use crate::types::lists::{BoundedList, ListRule, unique_by};
use crate::types::video::{VideoKind, VideoVersion};

/// Rule for the reception slots: 0 to 18.
#[derive(Debug)]
pub enum VideoSlotRule {}
impl RangeRule for VideoSlotRule {
    const FIELD: &'static str = "slot";
    const MIN: u64 = 0;
    const MAX: u64 = MAX_VIDEO_VIEWS as u64 - 1;
}

/// Reception slot of a viewer: 0 to 2 with sound, for the shares, 3 to 18
/// without sound, for the webcams. In JSON: an integer.
pub type VideoSlot = BoundedInt<VideoSlotRule>;

impl BoundedInt<VideoSlotRule> {
    /// First slot, that of a share.
    pub const FIRST: VideoSlot = VideoSlot::constant(0);

    /// What the slot receives.
    pub fn kind(self) -> VideoKind {
        if self.get() < MAX_SHARES_PER_CHANNEL as u64 {
            VideoKind::Share
        } else {
            VideoKind::Webcam
        }
    }
}

/// Number of a view, chosen by the viewer: a new one each time a slot
/// changes video. The server writes it on what it relays (RTP extension
/// `VIEW_MARK_EXTENSION_ID`), and the viewer drops what does not carry the
/// expected one: a picture of the previous video is never shown under the
/// name of the next. In JSON: an integer from 0 to 255.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ViewMark(pub u8);

impl ViewMark {
    /// Following number; 0 after 255.
    pub fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Version in which a viewer receives a video. In JSON: `"full"`, `"light"`
/// or `"paused"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewVersion {
    /// The full version.
    Full,
    /// The light version.
    Light,
    /// Nothing, neither picture nor sound: the viewer keeps the video among
    /// those they watch (F465).
    Paused,
}

/// Is the sound of a view received? In JSON: `"on"` or `"off"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewAudio {
    /// The sound of the share is received; only for a share, not paused.
    On,
    /// Without sound.
    Off,
}

/// A video asked for by a viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoView {
    /// Slot that receives it.
    pub slot: VideoSlot,
    /// Number of the view.
    pub mark: ViewMark,
    /// Who sends the video.
    pub user_id: UserId,
    /// Their share or their webcam.
    pub kind: VideoKind,
    /// Wanted version.
    pub version: ViewVersion,
    /// With or without its sound.
    pub audio: ViewAudio,
}

/// Rule for the views of a viewer: at most 19. What a view may ask for
/// (slot, sound, duplicates) is judged by the server, which answers
/// `invalid_state`.
#[derive(Debug)]
pub enum VideoViewsRule {}
impl ListRule for VideoViewsRule {
    type Item = VideoView;
    const FIELD: &'static str = "views";
    const MIN: usize = 0;
    const MAX: usize = MAX_VIDEO_VIEWS;
    fn check(_: &[VideoView]) -> Result<(), ValidationError> {
        Ok(())
    }
}

/// Everything a viewer watches; empty: nothing.
pub type VideoViews = BoundedList<VideoViewsRule>;

/// What the server serves of a view it had to lower (F487).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServedView {
    /// Slot of the view.
    pub slot: VideoSlot,
    /// Number of the view: a slot given to another video in the meantime
    /// does not take the state of the previous one.
    pub mark: ViewMark,
    /// Version served; `Paused`: no picture, though the sound of a share may
    /// go on.
    pub version: ViewVersion,
}

impl Named for ServedView {
    type Word = ViewVersion;
    const AT: &'static str = "/version";
}

/// Rule for the served views: at most 19, one per slot.
#[derive(Debug)]
pub enum ServedViewsRule {}
impl ListRule for ServedViewsRule {
    type Item = ServedView;
    const FIELD: &'static str = "views";
    const MIN: usize = 0;
    const MAX: usize = MAX_VIDEO_VIEWS;
    fn check(items: &[ServedView]) -> Result<(), ValidationError> {
        unique_by(items, |view| view.slot, Self::FIELD)
    }
}

/// What the server serves to a viewer, slot by slot.
pub type ServedViews = BoundedList<ServedViewsRule>;

impl Named for VideoVersion {
    type Word = Self;
    const AT: &'static str = "";
}

/// Rule for the versions wanted from a sender: at most one of each.
#[derive(Debug)]
pub enum WantedVersionsRule {}
impl ListRule for WantedVersionsRule {
    type Item = VideoVersion;
    const FIELD: &'static str = "versions";
    const MIN: usize = 0;
    const MAX: usize = 2;
    fn check(items: &[VideoVersion]) -> Result<(), ValidationError> {
        unique_by(items, |version| *version, Self::FIELD)
    }
}

/// Versions of a video that someone receives; empty: nothing to encode nor
/// send, sound included.
pub type WantedVersions = BoundedList<WantedVersionsRule>;
