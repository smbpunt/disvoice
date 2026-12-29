//! Error lines of `yt-dlp` turned into the failures of the protocol
//! (measures of T203).

use disvoice_protocol::RetryDelay;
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
    /// YouTube refuses this address, or slows it down. Also when nothing was
    /// asked, because it has just refused it (F564).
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
            RunError::TooLong { .. }
            | RunError::NotStarted(_)
            | RunError::TooLarge
            | RunError::Unreadable(_) => tracing::warn!("{}: {error}", job.name()),
        }
        match error {
            // YouTube can refuse, then keep silent.
            RunError::TooLong { stderr } if says_refused(&without_the_request(stderr, job)) => {
                Reason::AddressRefused
            }
            RunError::TooLong { .. } => Reason::Unreachable,
            RunError::NotStarted(_)
            | RunError::TooLarge
            | RunError::Unreadable(_)
            | RunError::Unwanted => Reason::Internal,
        }
    }

    /// Did YouTube answer, even that this video cannot be played? Then
    /// everything works.
    pub(super) fn is_answer(self) -> bool {
        match self {
            Reason::NotFound
            | Reason::NotPlayable
            | Reason::Live
            | Reason::AdultsOnly
            | Reason::TooLong => true,
            Reason::NoSound
            | Reason::AddressRefused
            | Reason::LinkRefused
            | Reason::Unreachable
            | Reason::Unknown
            | Reason::Internal => false,
        }
    }

    /// Failure told to the server. `retry_in_ms`: when YouTube can be asked
    /// again, if it refuses this address.
    pub(super) fn failure(self, retry_in_ms: RetryDelay) -> CompanionFailure {
        match self {
            Reason::NotFound => CompanionFailure::NotFound,
            Reason::NotPlayable => CompanionFailure::NotPlayable,
            // Told apart: three in a row, and the server stops the queue
            // instead of emptying it (F544).
            Reason::NoSound => CompanionFailure::UnsupportedAudio,
            Reason::Live => CompanionFailure::Live,
            Reason::AdultsOnly => CompanionFailure::AdultsOnly,
            Reason::TooLong => CompanionFailure::TooLong,
            Reason::AddressRefused => CompanionFailure::AddressRefused { retry_in_ms },
            Reason::LinkRefused | Reason::Unreachable | Reason::Unknown => {
                CompanionFailure::YoutubeUnavailable
            }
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
    (
        "content isn't available, try again later",
        Reason::AddressRefused,
    ),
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
    ("requested format is not available", Reason::NoSound),
    ("unviewable", Reason::NotPlayable),
    ("video unavailable", Reason::NotFound),
    ("video is unavailable", Reason::NotFound),
    ("video is not available", Reason::NotFound),
    ("http error 403", Reason::LinkRefused),
    ("unable to download", Reason::Unreachable),
    ("timed out", Reason::Unreachable),
    ("failed to resolve", Reason::Unreachable),
];

/// Meaning of the last error of `yt-dlp`. Its warnings never decide, unless
/// YouTube refuses the address and the error is only a vague consequence, not
/// an answer about the video.
pub(super) fn of_error(stderr: &str) -> Reason {
    let last = error_line(stderr)
        .and_then(of_text)
        .unwrap_or(Reason::Unknown);
    if !last.is_answer() && says_refused(stderr) {
        return Reason::AddressRefused;
    }
    last
}

/// Why a video that is known has no sound: only warnings say it then, and
/// those that answer about the video come first.
pub(super) fn of_missing_sound(stderr: &str) -> Reason {
    let mut warnings = stderr
        .lines()
        .filter(|line| line.starts_with("WARNING: [youtube]"))
        .filter_map(of_text);
    let first = warnings.clone().next();
    match warnings.find(|reason| reason.is_answer()) {
        Some(answer) => answer,
        None if says_refused(stderr) => Reason::AddressRefused,
        None => first.unwrap_or(Reason::NoSound),
    }
}

/// Does a run that failed, or that gave less than expected, say that YouTube
/// refuses this address? After a success, it would only mean that a second
/// try went through.
pub(super) fn says_refused(stderr: &str) -> bool {
    stderr
        .lines()
        .filter(|line| line.starts_with("WARNING:") || line.starts_with("ERROR:"))
        .any(|line| of_text(line) == Some(Reason::AddressRefused))
}

/// What `yt-dlp` says, without what it was asked, which it repeats: nobody
/// must stop the music of everyone by looking for "not a bot", or with a
/// playlist named "captcha".
///
/// It names the request first ("ERROR: [youtube:tab] captcha: …"), then in
/// addresses at most. The rest stays: a request can be a single letter.
pub(super) fn without_the_request(stderr: &str, job: Job<'_>) -> String {
    let request = match job {
        Job::Describe(video) | Job::Sound(video) => video.as_str(),
        Job::List(playlist) => playlist.as_str(),
        Job::Search(text) => text.as_str(),
    };
    let in_address = format!("={request}");
    let clean = |line: &str| match line.split_once("] ") {
        Some((source, said)) => {
            let said = said.replacen(request, "", 1).replace(&in_address, "=");
            format!("{source}] {said}")
        }
        None => line.to_owned(),
    };
    stderr.split_inclusive('\n').map(clean).collect()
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
mod tests;
