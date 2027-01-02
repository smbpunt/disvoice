//! Video of a voice channel (F468 to F473): shares and webcams, their
//! versions, and the limits an admin sets.

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::constants::{
    DEFAULT_WEBCAM_BITRATE_KBPS, DEFAULT_WEBCAMS_PER_CHANNEL, MAX_WEBCAM_BITRATE_KBPS,
    MAX_WEBCAMS_PER_CHANNEL, MIN_WEBCAM_BITRATE_KBPS,
};
use crate::error::ValidationError;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::ids::{ChannelId, UserId};
use crate::types::share::VideoBitrate;

/// What a video shows. In JSON: `"share"` or `"webcam"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoKind {
    /// A screen or a window.
    Share,
    /// A camera.
    Webcam,
}

/// Version of a video its sender can encode (F468). In JSON: `"full"` or
/// `"light"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoVersion {
    /// The quality chosen by the sender.
    Full,
    /// The small one, sent in addition: its size, pace and bitrate are
    /// fixed (`LIGHT_*` constants).
    Light,
}

/// Definition of a video: a box in which the picture fits, keeping its
/// proportions. From the smallest to the largest. In JSON: `"p480"`,
/// `"p720"`, `"p1080"` or `"p1440"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoDefinition {
    /// 854×480.
    P480,
    /// 1280×720.
    P720,
    /// 1920×1080.
    P1080,
    /// 2560×1440, "Source" for a share.
    P1440,
}

impl VideoDefinition {
    /// Width and height of the box, in pixels.
    pub fn size(self) -> (u32, u32) {
        match self {
            VideoDefinition::P480 => (854, 480),
            VideoDefinition::P720 => (1280, 720),
            VideoDefinition::P1080 => (1920, 1080),
            VideoDefinition::P1440 => (2560, 1440),
        }
    }

    /// `self` if it is between these two definitions; the error gives their
    /// heights.
    fn between(self, field: &'static str, min: Self, max: Self) -> Result<Self, ValidationError> {
        if (min..=max).contains(&self) {
            return Ok(self);
        }
        let height = |definition: Self| u64::from(definition.size().1);
        Err(ValidationError::OutOfRange {
            field,
            min: height(min),
            max: height(max),
            actual: height(self),
        })
    }
}

/// Definition of a share, from 720p to 1440p (F472). In JSON: a
/// `VideoDefinition`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "VideoDefinition", into = "VideoDefinition")]
pub struct ShareDefinition(VideoDefinition);

impl ShareDefinition {
    /// Largest one, the limit of a server never set.
    pub const MAX: ShareDefinition = ShareDefinition(VideoDefinition::P1440);

    /// Validates and builds the definition.
    pub fn new(definition: VideoDefinition) -> Result<Self, ValidationError> {
        definition
            .between("share_definition", VideoDefinition::P720, Self::MAX.0)
            .map(Self)
    }

    /// The definition.
    pub fn get(self) -> VideoDefinition {
        self.0
    }
}

impl TryFrom<VideoDefinition> for ShareDefinition {
    type Error = ValidationError;
    fn try_from(definition: VideoDefinition) -> Result<Self, Self::Error> {
        Self::new(definition)
    }
}

impl From<ShareDefinition> for VideoDefinition {
    fn from(definition: ShareDefinition) -> VideoDefinition {
        definition.0
    }
}

/// Definition of a webcam, from 480p to 1080p (F471, F473). In JSON: a
/// `VideoDefinition`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "VideoDefinition", into = "VideoDefinition")]
pub struct WebcamDefinition(VideoDefinition);

impl WebcamDefinition {
    /// Largest one, the limit of a server never set.
    pub const MAX: WebcamDefinition = WebcamDefinition(VideoDefinition::P1080);

    /// What a webcam is sent in unless its owner chooses otherwise (F471).
    pub const DEFAULT: WebcamDefinition = WebcamDefinition(VideoDefinition::P720);

    /// Every definition, from the smallest.
    pub const ALL: [WebcamDefinition; 3] = [
        WebcamDefinition(VideoDefinition::P480),
        WebcamDefinition::DEFAULT,
        WebcamDefinition::MAX,
    ];

    /// Validates and builds the definition.
    pub fn new(definition: VideoDefinition) -> Result<Self, ValidationError> {
        definition
            .between("webcam_definition", VideoDefinition::P480, Self::MAX.0)
            .map(Self)
    }

    /// The definition.
    pub fn get(self) -> VideoDefinition {
        self.0
    }
}

impl TryFrom<VideoDefinition> for WebcamDefinition {
    type Error = ValidationError;
    fn try_from(definition: VideoDefinition) -> Result<Self, Self::Error> {
        Self::new(definition)
    }
}

impl From<WebcamDefinition> for VideoDefinition {
    fn from(definition: WebcamDefinition) -> VideoDefinition {
        definition.0
    }
}

/// Frame rate of a share (F472). In JSON: the integer `30` or `60`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub enum FrameRate {
    /// 30 frames per second.
    Fps30,
    /// 60 frames per second.
    Fps60,
}

impl FrameRate {
    /// Validates and builds a frame rate.
    pub fn from_fps(fps: u32) -> Result<Self, ValidationError> {
        const FIELD: &str = "frame_rate";
        match fps {
            30 => Ok(FrameRate::Fps30),
            60 => Ok(FrameRate::Fps60),
            31..60 => Err(ValidationError::NotAMultiple {
                field: FIELD,
                step: 30,
                actual: fps.into(),
            }),
            0..30 | 61.. => Err(ValidationError::OutOfRange {
                field: FIELD,
                min: 30,
                max: 60,
                actual: fps.into(),
            }),
        }
    }

    /// Frames per second.
    pub fn fps(self) -> u32 {
        match self {
            FrameRate::Fps30 => 30,
            FrameRate::Fps60 => 60,
        }
    }
}

impl TryFrom<u32> for FrameRate {
    type Error = ValidationError;
    fn try_from(fps: u32) -> Result<Self, Self::Error> {
        Self::from_fps(fps)
    }
}

impl From<FrameRate> for u32 {
    fn from(rate: FrameRate) -> u32 {
        rate.fps()
    }
}

/// Rule for the maximum bitrate of a webcam: 500 to 6,000 kbit/s (F473).
#[derive(Debug)]
pub enum WebcamBitrateRule {}
impl RangeRule for WebcamBitrateRule {
    const FIELD: &'static str = "webcam_bitrate";
    const MIN: u64 = MIN_WEBCAM_BITRATE_KBPS as u64;
    const MAX: u64 = MAX_WEBCAM_BITRATE_KBPS as u64;
}

/// Maximum bitrate of a webcam, in kbit/s (F473).
pub type WebcamBitrate = BoundedInt<WebcamBitrateRule>;

/// Rule for the number of webcams of a channel: 1 to 16 (F470).
#[derive(Debug)]
pub enum WebcamsPerChannelRule {}
impl RangeRule for WebcamsPerChannelRule {
    const FIELD: &'static str = "webcams_per_channel";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_WEBCAMS_PER_CHANNEL as u64;
}

/// Maximum number of webcams in a channel (F470).
pub type WebcamsPerChannel = BoundedInt<WebcamsPerChannelRule>;

/// Limits of the videos, one set for the whole server (F125, F470, F472,
/// F473).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoLimits {
    /// Largest definition of a share.
    pub share_definition: ShareDefinition,
    /// Highest frame rate of a share.
    pub share_frame_rate: FrameRate,
    /// Maximum bitrate of a share.
    pub share_bitrate: VideoBitrate,
    /// Largest definition of a webcam.
    pub webcam_definition: WebcamDefinition,
    /// Maximum bitrate of a webcam.
    pub webcam_bitrate: WebcamBitrate,
    /// Maximum number of webcams in a channel.
    pub webcams_per_channel: WebcamsPerChannel,
}

/// Reads the limits told by the server: a definition that this version does
/// not know, or not that large, is the largest one it has there; an unknown
/// frame rate is the closest one under it. The user chooses among those.
pub(crate) fn received_limits<'de, D>(deserializer: D) -> Result<VideoLimits, D::Error>
where
    D: Deserializer<'de>,
{
    let mut limits = Value::deserialize(deserializer)?;
    let largest = [
        ("share_definition", ShareDefinition::MAX.get()),
        ("webcam_definition", WebcamDefinition::MAX.get()),
    ];
    for (field, largest) in largest {
        let Some(told) = limits.get(field).filter(|told| told.is_string()) else {
            continue;
        };
        let known = VideoDefinition::deserialize(told);
        if known.map_or(true, |known| known > largest) {
            limits[field] = serde_json::to_value(largest).map_err(D::Error::custom)?;
        }
    }
    let rate = limits.get("share_frame_rate").and_then(Value::as_u64);
    let closest = match rate {
        Some(60..) => Some(FrameRate::Fps60),
        Some(30..60) => Some(FrameRate::Fps30),
        // Under the smallest one: malformed.
        Some(0..30) | None => None,
    };
    if let Some(closest) = closest {
        limits["share_frame_rate"] = closest.fps().into();
    }
    VideoLimits::deserialize(limits).map_err(D::Error::custom)
}

/// Limits of a server never set.
impl Default for VideoLimits {
    fn default() -> Self {
        Self {
            share_definition: ShareDefinition::MAX,
            share_frame_rate: FrameRate::Fps60,
            share_bitrate: VideoBitrate::DEFAULT,
            webcam_definition: WebcamDefinition::MAX,
            webcam_bitrate: const { WebcamBitrate::constant(DEFAULT_WEBCAM_BITRATE_KBPS as u64) },
            webcams_per_channel: const {
                WebcamsPerChannel::constant(DEFAULT_WEBCAMS_PER_CHANNEL as u64)
            },
        }
    }
}

/// Webcam on in a voice channel (F478).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebcamInfo {
    /// Whose webcam.
    pub user_id: UserId,
    /// Voice channel where it is shown.
    pub channel_id: ChannelId,
}
