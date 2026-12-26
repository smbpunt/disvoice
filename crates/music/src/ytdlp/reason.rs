//! Error lines of `yt-dlp` turned into the failures of the protocol
//! (measures of T203).

use disvoice_protocol::companion::CompanionFailure;

use super::arguments::Job;
use super::run::RunError;

/// Longest part of an unknown error kept in the log, in characters.
const LOGGED: usize = 200;

/// Why a run gave nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reason {
    /// Private, deleted or unknown.
    NotFound,
    /// Refused by YouTube for this country, this kind of video...
    NotPlayable,
    /// Known, but without a sound, and YouTube does not say why: this video
    /// has none, or `yt-dlp` does not manage to find it any more.
    NoSound,
    /// Live stream, or not started yet.
    Live,
    /// Reserved for adults.
    AdultsOnly,
    /// Longer than 12 hours.
    TooLong,
    /// YouTube refuses this address, or slows it down.
    AddressRefused,
    /// YouTube refuses the link it has just given (HTTP 403): a new one may
    /// work.
    LinkRefused,
    /// YouTube cannot be reached, or `yt-dlp` was stopped by its duration.
    Unreachable,
    /// Something `yt-dlp` never said during the measures.
    Unknown,
    /// Not the fault of YouTube: `yt-dlp` missing, or stopped by its limits.
    Internal,
}

impl Reason {
    /// Why a run was stopped, also said in the log.
    pub(super) fn of_run(error: &RunError, job: Job<'_>) -> Self {
        match error {
            // Nobody waits for this reason.
            RunError::Unwanted => return Reason::Internal,
            RunError::TooLong
            | RunError::NotStarted(_)
            | RunError::TooLarge
            | RunError::Unreadable(_) => tracing::warn!("{}: {error}", job.name()),
        }
        match error {
            RunError::TooLong => Reason::Unreachable,
            RunError::NotStarted(_)
            | RunError::TooLarge
            | RunError::Unreadable(_)
            | RunError::Unwanted => Reason::Internal,
        }
    }

    /// Failure told to the server.
    pub(super) fn failure(self) -> CompanionFailure {
        match self {
            Reason::NotFound => CompanionFailure::NotFound,
            Reason::NotPlayable | Reason::NoSound => CompanionFailure::NotPlayable,
            Reason::Live => CompanionFailure::Live,
            Reason::AdultsOnly => CompanionFailure::AdultsOnly,
            Reason::TooLong => CompanionFailure::TooLong,
            Reason::AddressRefused
            | Reason::LinkRefused
            | Reason::Unreachable
            | Reason::Unknown => CompanionFailure::YoutubeUnavailable,
            Reason::Internal => CompanionFailure::Internal,
        }
    }

    /// Can another client of YouTube, the one that needs a JavaScript
    /// engine, do better?
    pub(super) fn depends_on_the_client(self) -> bool {
        match self {
            Reason::NotPlayable | Reason::NoSound | Reason::LinkRefused | Reason::Unknown => true,
            Reason::NotFound
            | Reason::Live
            | Reason::AdultsOnly
            | Reason::TooLong
            | Reason::AddressRefused
            | Reason::Unreachable
            | Reason::Internal => false,
        }
    }

    /// Is it an answer of YouTube, better than the vague reason of a first
    /// try?
    pub(super) fn is_precise(self) -> bool {
        match self {
            Reason::NotFound
            | Reason::Live
            | Reason::AdultsOnly
            | Reason::TooLong
            | Reason::AddressRefused => true,
            Reason::NotPlayable
            | Reason::NoSound
            | Reason::LinkRefused
            | Reason::Unreachable
            | Reason::Unknown
            | Reason::Internal => false,
        }
    }
}

/// Words of an error, in lowercase, and what they mean. The first line that
/// matches wins: the refusals of the address come first, since "Sign in to
/// confirm you're not a bot" starts like "Sign in to confirm your age".
const RULES: &[(&str, Reason)] = &[
    ("not a bot", Reason::AddressRefused),
    ("captcha", Reason::AddressRefused),
    ("ip is likely being blocked", Reason::AddressRefused),
    ("rate-limited", Reason::AddressRefused),
    ("try again later", Reason::AddressRefused),
    ("http error 429", Reason::AddressRefused),
    ("too many requests", Reason::AddressRefused),
    ("confirm your age", Reason::AdultsOnly),
    ("age-restricted", Reason::AdultsOnly),
    ("inappropriate for some users", Reason::AdultsOnly),
    ("live event will begin", Reason::Live),
    ("premieres in", Reason::Live),
    ("live stream recording is not available", Reason::Live),
    ("private video", Reason::NotFound),
    ("video is private", Reason::NotFound),
    ("playlist is private", Reason::NotFound),
    ("has been removed", Reason::NotFound),
    ("no longer available", Reason::NotFound),
    ("has been terminated", Reason::NotFound),
    ("does not exist", Reason::NotFound),
    ("incomplete youtube id", Reason::NotFound),
    ("available in your country", Reason::NotPlayable),
    ("blocked it", Reason::NotPlayable),
    ("members-only", Reason::NotPlayable),
    ("join this channel", Reason::NotPlayable),
    ("music premium members", Reason::NotPlayable),
    ("requires payment", Reason::NotPlayable),
    ("drm protected", Reason::NotPlayable),
    ("requested format is not available", Reason::NotPlayable),
    ("unviewable", Reason::NotPlayable),
    ("video unavailable", Reason::NotFound),
    ("video is unavailable", Reason::NotFound),
    ("video is not available", Reason::NotFound),
    ("http error 403", Reason::LinkRefused),
    ("unable to download", Reason::Unreachable),
    ("timed out", Reason::Unreachable),
    ("failed to resolve", Reason::Unreachable),
];

/// Meaning of the last error of `yt-dlp`; its warnings never decide.
pub(super) fn of_error(stderr: &str) -> Reason {
    error_line(stderr)
        .and_then(of_text)
        .unwrap_or(Reason::Unknown)
}

/// Why a video that is known has no sound: only warnings say it then.
pub(super) fn of_missing_sound(stderr: &str) -> Reason {
    stderr
        .lines()
        .filter(|line| line.starts_with("WARNING: [youtube]"))
        .find_map(of_text)
        .unwrap_or(Reason::NoSound)
}

fn of_text(text: &str) -> Option<Reason> {
    let text = text.to_lowercase().replace('\u{2019}', "'");
    RULES
        .iter()
        .find_map(|(words, reason)| text.contains(words).then_some(*reason))
}

fn error_line(stderr: &str) -> Option<&str> {
    stderr.lines().rev().find(|line| line.starts_with("ERROR:"))
}

/// Last error, for the log of the admin: only its plain words, so neither a
/// link, nor an address, nor an identifier.
pub(super) fn loggable(stderr: &str) -> String {
    let plain = |word: &str| {
        let word = word.trim_matches(|c: char| c.is_ascii_punctuation());
        let number = word.len() <= 3 && word.chars().all(|c| c.is_ascii_digit());
        let letters = |c: char| c.is_ascii_alphabetic() || matches!(c, '\'' | '-');
        number || word.chars().all(letters)
    };
    let line = error_line(stderr).unwrap_or("no error line");
    // "ERROR: [youtube] <identifier>: …": some identifiers are only letters.
    let named = |place: usize, word: &str| place == 2 && word.ends_with(':');
    let words: Vec<&str> = line
        .split_whitespace()
        .enumerate()
        .map(|(place, word)| {
            if plain(word) && !named(place, word) {
                word
            } else {
                "[…]"
            }
        })
        .collect();
    words.join(" ").chars().take(LOGGED).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F520: the messages noted in T203, each with its reason.
    #[test]
    fn known_errors_give_their_reason() {
        for (said, reason) in [
            (
                "Private video. Sign in if you've been granted access",
                Reason::NotFound,
            ),
            (
                "This video has been removed by the uploader",
                Reason::NotFound,
            ),
            (
                "Video unavailable. This video is unavailable",
                Reason::NotFound,
            ),
            ("This video is not available", Reason::NotFound),
            ("The playlist does not exist.", Reason::NotFound),
            (
                "The uploader has not made this video available in your country",
                Reason::NotPlayable,
            ),
            (
                "Sign in to confirm your age. This video may be inappropriate for some users.",
                Reason::AdultsOnly,
            ),
            (
                "Sign in to confirm you\u{2019}re not a bot. Use --cookies",
                Reason::AddressRefused,
            ),
            ("HTTP Error 429: Too Many Requests", Reason::AddressRefused),
            ("This live stream recording is not available.", Reason::Live),
            ("This live event will begin in 3 hours.", Reason::Live),
            (
                "unable to download video data: HTTP Error 403: Forbidden",
                Reason::LinkRefused,
            ),
            (
                "Unable to download API page: timed out",
                Reason::Unreachable,
            ),
            ("Something new", Reason::Unknown),
        ] {
            let stderr = format!("WARNING: private video\nERROR: [youtube] aaaaaaaaaaa: {said}\n");
            assert_eq!(of_error(&stderr), reason, "{said}");
        }
        assert_eq!(of_error(""), Reason::Unknown);
        assert_eq!(of_error("WARNING: private video"), Reason::Unknown);
    }

    #[test]
    fn a_warning_can_say_why_a_known_video_has_no_sound() {
        assert_eq!(of_missing_sound(""), Reason::NoSound);
        let live = "WARNING: [youtube] a: This live event will begin in 2 days.";
        assert_eq!(of_missing_sound(live), Reason::Live);
    }

    /// No signed link, no IP address, no identifier in the log.
    #[test]
    fn a_logged_error_keeps_plain_words_only() {
        let stderr = "ERROR: [youtube] a1B2c3D4e5F: refused 192.0.2.20 (2001:db8::5) \
                      https://r1.googlevideo.com/x?ip=1&sig=abc fe::ab HTTP Error 418: No";
        assert_eq!(
            loggable(stderr),
            "ERROR: [youtube] […] refused […] […] […] […] HTTP Error 418: No"
        );
        let letters = "ERROR: [youtube] dQwAbCdEfGh: Something new";
        assert_eq!(loggable(letters), "ERROR: [youtube] […] Something new");
        assert_eq!(loggable("anything https://a"), "no error line");
        let long = format!("ERROR: {}", "word ".repeat(1000));
        assert_eq!(loggable(&long).chars().count(), LOGGED);
    }
}
