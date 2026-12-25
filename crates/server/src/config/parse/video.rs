//! Limits of the videos at the root of the file (F125, F470, F472, F473):
//! each one optional, with its default.

use disvoice_protocol::{
    FrameRate, ShareDefinition, VideoBitrate, VideoDefinition, VideoLimits, WebcamBitrate,
    WebcamDefinition, WebcamsPerChannel,
};
use toml_edit::Item;

use super::super::vocabulary as word;
use super::ParseError;
use super::fields::{Fields, FromItem, convert, word_of};

/// The six limits, each at its default when absent.
pub(super) fn video_limits(root: &Fields) -> Result<VideoLimits, ParseError> {
    let defaults = VideoLimits::default();
    Ok(VideoLimits {
        share_definition: root
            .optional(word::SHARE_MAX_DEFINITION, convert)?
            .unwrap_or(defaults.share_definition),
        share_frame_rate: root
            .optional(word::SHARE_MAX_FRAME_RATE, convert)?
            .unwrap_or(defaults.share_frame_rate),
        share_bitrate: root
            .optional(word::SHARE_MAX_BITRATE, convert)?
            .unwrap_or(defaults.share_bitrate),
        webcam_definition: root
            .optional(word::WEBCAM_MAX_DEFINITION, convert)?
            .unwrap_or(defaults.webcam_definition),
        webcam_bitrate: root
            .optional(word::WEBCAM_MAX_BITRATE, convert)?
            .unwrap_or(defaults.webcam_bitrate),
        webcams_per_channel: root
            .optional(word::WEBCAMS_PER_CHANNEL, convert)?
            .unwrap_or(defaults.webcams_per_channel),
    })
}

impl FromItem for VideoBitrate {
    fn from_item(item: &Item) -> Result<Self, String> {
        VideoBitrate::from_kbps(u32::from_item(item)?)
            .map_err(|_| "de 1000 à 20000 kbit/s".to_owned())
    }
}

/// Definition accepted by `new`, or the list of the words it accepts.
fn definition<T, E>(
    item: &Item,
    new: fn(VideoDefinition) -> Result<T, E>,
    expected: &str,
) -> Result<T, String> {
    let read = word_of(item, word::definition_from, expected)?;
    new(read).map_err(|_| format!("{expected} attendu"))
}

impl FromItem for ShareDefinition {
    fn from_item(item: &Item) -> Result<Self, String> {
        let expected = "\"720p\", \"1080p\" ou \"1440p\"";
        definition(item, ShareDefinition::new, expected)
    }
}

impl FromItem for WebcamDefinition {
    fn from_item(item: &Item) -> Result<Self, String> {
        let expected = "\"480p\", \"720p\" ou \"1080p\"";
        definition(item, WebcamDefinition::new, expected)
    }
}

impl FromItem for FrameRate {
    fn from_item(item: &Item) -> Result<Self, String> {
        const EXPECTED: &str = "30 ou 60 attendu";
        let fps = u32::from_item(item).map_err(|_| EXPECTED)?;
        FrameRate::from_fps(fps).map_err(|_| EXPECTED.to_owned())
    }
}

impl FromItem for WebcamBitrate {
    fn from_item(item: &Item) -> Result<Self, String> {
        WebcamBitrate::new(u32::from_item(item)?.into())
            .map_err(|_| "de 500 à 6000 kbit/s".to_owned())
    }
}

impl FromItem for WebcamsPerChannel {
    fn from_item(item: &Item) -> Result<Self, String> {
        WebcamsPerChannel::new(u32::from_item(item)?.into()).map_err(|_| "de 1 à 16".to_owned())
    }
}
