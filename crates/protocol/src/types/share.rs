//! Screen sharing (F117 to F125): a channel's right to share, ongoing
//! shares and bitrate cap.

use serde::{Deserialize, Serialize};

use crate::constants::{
    DEFAULT_VIDEO_BITRATE_KBPS, MAX_VIDEO_BITRATE_KBPS, MIN_VIDEO_BITRATE_KBPS,
};
use crate::error::ValidationError;
use crate::types::ids::{ChannelId, UserId};

/// Who can share their screen in a voice channel (F119). In JSON:
/// `"everyone"`, `"admins"` or `"nobody"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharePolicy {
    /// Any participant of the channel; default value.
    #[default]
    Everyone,
    /// Admins only.
    Admins,
    /// Nobody.
    Nobody,
}

/// What is shared. In JSON: `"screen"` or `"window"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareSource {
    /// A whole screen.
    Screen,
    /// A window.
    Window,
}

/// Does the share carry sound (F122)? In JSON: `"with_audio"` or
/// `"silent"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareAudio {
    /// With the sound of the system or of the application.
    WithAudio,
    /// Without sound: the system cannot capture it.
    Silent,
}

/// Why the sharer stops their share, as their client says it (F124, F555). In
/// JSON: `"requested"` or `"source_closed"`. The server keeps the last word
/// ([`ShareStopReason`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareEnd {
    /// Someone wants it, or it can no longer be sent.
    Requested,
    /// The shared window closed, or its application.
    SourceClosed,
}

/// Why a share stops (F119, F124, F555). In JSON: `"stopped"`,
/// `"source_closed"`, `"left_voice"`, `"not_allowed"` or `"stopped_by_admin"`.
/// A webcam never stops by `"source_closed"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareStopReason {
    /// The sharer stopped it.
    Stopped,
    /// The shared window closed, or its application (F555).
    SourceClosed,
    /// The sharer left voice: departure, move, removal or
    /// disconnection.
    LeftVoice,
    /// The channel's right to share no longer allows it.
    NotAllowed,
    /// An admin stopped it.
    StoppedByAdmin,
}

/// Maximum bitrate of a share, in kbit/s, from 1,000 to 20,000 (F125). In
/// JSON: an integer (e.g. `8000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct VideoBitrate(u32);

impl VideoBitrate {
    /// Default cap: 8,000 kbit/s.
    pub const DEFAULT: VideoBitrate = VideoBitrate(DEFAULT_VIDEO_BITRATE_KBPS);

    /// Validates and builds a bitrate in kbit/s.
    pub fn from_kbps(kbps: u32) -> Result<Self, ValidationError> {
        if (MIN_VIDEO_BITRATE_KBPS..=MAX_VIDEO_BITRATE_KBPS).contains(&kbps) {
            Ok(Self(kbps))
        } else {
            Err(ValidationError::OutOfRange {
                field: "video_bitrate",
                min: MIN_VIDEO_BITRATE_KBPS.into(),
                max: MAX_VIDEO_BITRATE_KBPS.into(),
                actual: kbps.into(),
            })
        }
    }

    /// Bitrate in kbit/s.
    pub fn kbps(self) -> u32 {
        self.0
    }
}

impl Default for VideoBitrate {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl TryFrom<u32> for VideoBitrate {
    type Error = ValidationError;
    fn try_from(kbps: u32) -> Result<Self, Self::Error> {
        Self::from_kbps(kbps)
    }
}

impl From<VideoBitrate> for u32 {
    fn from(bitrate: VideoBitrate) -> u32 {
        bitrate.0
    }
}

/// Ongoing share in a voice channel (F120).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareInfo {
    /// Sharer.
    pub user_id: UserId,
    /// Voice channel of the share.
    pub channel_id: ChannelId,
    /// Whole screen or window.
    pub source: ShareSource,
    /// With or without sound.
    pub audio: ShareAudio,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_bitrate_bounds() {
        assert!(VideoBitrate::from_kbps(999).is_err());
        assert!(VideoBitrate::from_kbps(1000).is_ok());
        assert!(VideoBitrate::from_kbps(20_000).is_ok());
        assert!(VideoBitrate::from_kbps(20_001).is_err());
        assert_eq!(VideoBitrate::default().kbps(), 8000);
        assert!(serde_json::from_str::<VideoBitrate>("50").is_err());
    }

    #[test]
    fn words_are_snake_case() {
        let words = serde_json::to_string(&(
            SharePolicy::Nobody,
            ShareAudio::WithAudio,
            ShareStopReason::StoppedByAdmin,
            ShareStopReason::SourceClosed,
            ShareEnd::SourceClosed,
        ))
        .unwrap();
        let expected =
            r#"["nobody","with_audio","stopped_by_admin","source_closed","source_closed"]"#;
        assert_eq!(words, expected);
        // Only the server says that an admin did it.
        assert!(serde_json::from_str::<ShareEnd>(r#""stopped_by_admin""#).is_err());
        assert_eq!(SharePolicy::default(), SharePolicy::Everyone);
    }
}
