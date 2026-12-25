//! Error lines of `yt-dlp` turned into the failure reasons of protocol 14.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    NotFound,
    NotPlayable,
    Live,
    AdultsOnly,
    TooLong,
    /// `youtube_unavailable`, by what caused it.
    Blocked,
    RateLimited,
    Network,
    Timeout,
    Unknown,
}

impl Reason {
    pub fn protocol(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::NotPlayable => "not_playable",
            Self::Live => "live",
            Self::AdultsOnly => "adults_only",
            Self::TooLong => "too_long",
            Self::Blocked | Self::RateLimited | Self::Network | Self::Timeout | Self::Unknown => {
                "youtube_unavailable"
            }
        }
    }

    /// The answer is about the video itself: another try would say the same.
    pub fn is_final(self) -> bool {
        matches!(
            self,
            Self::NotFound | Self::Live | Self::AdultsOnly | Self::TooLong
        )
    }

    /// The address is refused: every further request makes it worse.
    pub fn stops_everything(self) -> bool {
        matches!(self, Self::Blocked | Self::RateLimited)
    }
}

/// First rule that matches wins: refusals of the address come before the
/// refusals of a video, since both start with "Sign in to confirm".
const RULES: &[(&str, Reason)] = &[
    ("not a bot", Reason::Blocked),
    ("captcha", Reason::Blocked),
    ("ip is likely being blocked", Reason::Blocked),
    ("rate-limited", Reason::RateLimited),
    ("try again later", Reason::RateLimited),
    ("http error 429", Reason::RateLimited),
    ("too many requests", Reason::RateLimited),
    ("confirm your age", Reason::AdultsOnly),
    ("age-restricted", Reason::AdultsOnly),
    ("inappropriate for some users", Reason::AdultsOnly),
    ("live event will begin", Reason::Live),
    ("premieres in", Reason::Live),
    ("live stream recording is not available", Reason::Live),
    ("private video", Reason::NotFound),
    ("video is private", Reason::NotFound),
    ("has been removed", Reason::NotFound),
    ("no longer available", Reason::NotFound),
    (
        "account associated with this video has been terminated",
        Reason::NotFound,
    ),
    ("does not exist", Reason::NotFound),
    ("incomplete youtube id", Reason::NotFound),
    (
        "not made this video available in your country",
        Reason::NotPlayable,
    ),
    ("not available in your country", Reason::NotPlayable),
    ("blocked it", Reason::NotPlayable),
    ("members-only", Reason::NotPlayable),
    ("join this channel", Reason::NotPlayable),
    ("music premium members", Reason::NotPlayable),
    ("requires payment", Reason::NotPlayable),
    ("drm protected", Reason::NotPlayable),
    ("requested format is not available", Reason::NotPlayable),
    ("video unavailable", Reason::NotFound),
    ("video is not available", Reason::NotFound),
    ("unable to download", Reason::Network),
    ("timed out", Reason::Network),
    ("failed to resolve", Reason::Network),
];

/// The last `ERROR:` line decides; warnings never do.
pub fn classify(stderr: &str, timed_out: bool) -> Reason {
    if timed_out {
        return Reason::Timeout;
    }
    let Some(line) = error_line(stderr) else {
        return Reason::Unknown;
    };
    let line = line.to_lowercase().replace('\u{2019}', "'");
    RULES
        .iter()
        .find(|(text, _)| line.contains(text))
        .map_or(Reason::Unknown, |(_, reason)| *reason)
}

pub fn error_line(stderr: &str) -> Option<&str> {
    stderr.lines().rev().find(|l| l.starts_with("ERROR:"))
}
