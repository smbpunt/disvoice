//! What the page of the player says: JSON text from a page that also holds
//! YouTube, so read as if it came from the network. An unknown message, a
//! number that is none or a text too long is nothing at all.

use std::time::Duration;

use serde::Deserialize;

use super::{PlayerMute, PlayerSound, PlayerVolume};

/// Longest message read, in bytes; a sample takes about a hundred.
const MAX_TEXT: usize = 4096;

/// Longest line kept for the log.
const MAX_LOG: usize = 300;

/// Furthest position or length believed: beyond any video, and what a live
/// that never stopped would give is cut there.
const FURTHEST: Duration = Duration::from_secs(1000 * 3600);

/// Speeds that make sense, in times the normal one.
const SPEEDS: std::ops::RangeInclusive<f64> = 0.05..=16.0;

/// State of the player, as YouTube names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerState {
    /// Not started.
    Unstarted,
    /// At the end.
    Ended,
    /// Playing; an advertisement too, supposedly.
    Playing,
    /// Paused, by anyone.
    Paused,
    /// Waiting for the pictures.
    Loading,
    /// Ready to start.
    Cued,
}

impl PlayerState {
    fn from_code(code: i64) -> Option<Self> {
        match code {
            -1 => Some(Self::Unstarted),
            0 => Some(Self::Ended),
            1 => Some(Self::Playing),
            2 => Some(Self::Paused),
            3 => Some(Self::Loading),
            5 => Some(Self::Cued),
            _ => None,
        }
    }
}

/// Where the player is, asked by [`PlayerOrder::Sample`].
///
/// [`PlayerOrder::Sample`]: super::PlayerOrder::Sample
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerSample {
    /// Position.
    pub position: Duration,
    /// Length; `None` while the player does not know it.
    pub duration: Option<Duration>,
    /// What it does.
    pub state: PlayerState,
    /// Speed, in percent of the normal one.
    pub speed: u32,
    /// Its sound; `None` while the player does not say it.
    pub sound: Option<PlayerSound>,
}

/// Why a player cannot go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerFault {
    /// YouTube refuses this video here: forbidden outside its site, private,
    /// removed, blocked in the country (F536). It never says which.
    Refused,
    /// Anything else: the page, the network, the component once started. Seen
    /// by this person alone.
    Broken,
    /// The component did not start, or went away before our page said a word
    /// (F538).
    NotStarted,
}

/// What a player says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerEvent {
    /// It takes orders. The length is known from here on, except for a live.
    Ready {
        /// Length of the video.
        duration: Option<Duration>,
    },
    /// Answer to a sample asked.
    Sample(PlayerSample),
    /// The system wants a click in the player before any sound.
    NeedsClick,
    /// It will not play.
    Failed(PlayerFault),
}

/// A message of the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageMessage {
    /// The page is there, without YouTube yet: it waits for the video.
    Loaded,
    /// For the rules.
    Player(PlayerEvent),
    /// For the log of the client, cut and without control characters.
    Log(String),
}

/// The message as the page writes it.
#[derive(Deserialize)]
#[serde(tag = "k", rename_all = "snake_case")]
enum Raw {
    Loaded,
    Ready {
        d: Option<f64>,
    },
    Sample {
        t: Option<f64>,
        d: Option<f64>,
        s: Option<i64>,
        r: Option<f64>,
        v: Option<f64>,
        m: Option<bool>,
    },
    Blocked,
    Error {
        code: Option<i64>,
    },
    Log {
        m: String,
    },
}

impl PageMessage {
    /// Reads a message: `{"k": "loaded"}`, `{"k": "ready", "d"}`,
    /// `{"k": "sample", "t", "d", "s", "r", "v", "m"}`, `{"k": "blocked"}` (the system
    /// refuses to start by itself), `{"k": "error", "code"}` or
    /// `{"k": "log", "m"}`; other fields are ignored. `None` for anything
    /// else.
    pub fn read(text: &str) -> Option<Self> {
        if text.len() > MAX_TEXT {
            return None;
        }
        match serde_json::from_str(text).ok()? {
            Raw::Loaded => Some(Self::Loaded),
            Raw::Ready { d } => Some(Self::Player(PlayerEvent::Ready {
                duration: length(d),
            })),
            Raw::Sample { t, d, s, r, v, m } => {
                Some(Self::Player(PlayerEvent::Sample(PlayerSample {
                    position: seconds(t?)?,
                    duration: length(d),
                    state: PlayerState::from_code(s?)?,
                    speed: speed(r)?,
                    sound: sound(v, m),
                })))
            }
            Raw::Blocked => Some(Self::Player(PlayerEvent::NeedsClick)),
            Raw::Error { code } => Some(Self::Player(PlayerEvent::Failed(fault(code)))),
            Raw::Log { m } => Some(Self::Log(log_line(&m))),
        }
    }
}

/// YouTube answers 150 to nearly everything (T202); 100 and 101 are the two
/// others it documents for a refused video. 153 is our own page not being
/// recognized: never the fault of the video.
fn fault(code: Option<i64>) -> PlayerFault {
    match code {
        Some(100 | 101 | 150) => PlayerFault::Refused,
        Some(_) | None => PlayerFault::Broken,
    }
}

/// Not negative, a number, and no further than [`FURTHEST`].
fn seconds(value: f64) -> Option<Duration> {
    let bounded = value.min(FURTHEST.as_secs_f64());
    Duration::try_from_secs_f64(bounded).ok()
}

/// The player says 0 for a length it does not know.
fn length(value: Option<f64>) -> Option<Duration> {
    value.and_then(seconds).filter(|length| !length.is_zero())
}

fn speed(value: Option<f64>) -> Option<u32> {
    let value = value.unwrap_or(1.0);
    // In [5, 1600]: fits in a u32.
    SPEEDS
        .contains(&value)
        .then(|| (value * 100.0).round() as u32)
}

/// Both or nothing: a volume that makes no sense says nothing.
fn sound(volume: Option<f64>, muted: Option<bool>) -> Option<PlayerSound> {
    let volume = volume.filter(|volume| (0.0..=100.0).contains(volume))?;
    Some(PlayerSound {
        volume: PlayerVolume::from_level(volume as f32 / 100.0),
        mute: if muted? {
            PlayerMute::On
        } else {
            PlayerMute::Off
        },
    })
}

fn log_line(text: &str) -> String {
    let printable = text.chars().filter(|one| !one.is_control());
    printable.take(MAX_LOG).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(text: &str) -> Option<PlayerEvent> {
        match PageMessage::read(text)? {
            PageMessage::Player(event) => Some(event),
            PageMessage::Loaded | PageMessage::Log(_) => None,
        }
    }

    #[test]
    fn every_message_of_the_page_is_read() {
        assert_eq!(
            PageMessage::read(r#"{"k":"loaded","now":1}"#),
            Some(PageMessage::Loaded)
        );
        assert_eq!(
            event(r#"{"k":"ready","d":212.5,"v":50}"#),
            Some(PlayerEvent::Ready {
                duration: Some(Duration::from_millis(212_500))
            })
        );
        assert_eq!(
            event(r#"{"k":"sample","t":61.25,"d":212,"s":1,"r":1.25,"v":37,"m":true,"q":"hd"}"#),
            Some(PlayerEvent::Sample(PlayerSample {
                position: Duration::from_millis(61_250),
                duration: Some(Duration::from_secs(212)),
                state: PlayerState::Playing,
                speed: 125,
                sound: Some(PlayerSound {
                    volume: PlayerVolume::from_level(0.37),
                    mute: PlayerMute::On,
                }),
            }))
        );
        assert_eq!(event(r#"{"k":"blocked"}"#), Some(PlayerEvent::NeedsClick));
    }

    /// F536: only what YouTube refuses is reported to the others; 153, our own
    /// page, is not.
    #[test]
    fn only_a_video_refused_by_youtube_is_refused() {
        for (code, fault) in [
            ("150", PlayerFault::Refused),
            ("101", PlayerFault::Refused),
            ("100", PlayerFault::Refused),
            ("153", PlayerFault::Broken),
            ("5", PlayerFault::Broken),
            ("null", PlayerFault::Broken),
        ] {
            let text = format!(r#"{{"k":"error","code":{code}}}"#);
            assert_eq!(event(&text), Some(PlayerEvent::Failed(fault)), "{code}");
        }
    }

    #[test]
    fn a_hostile_message_is_nothing() {
        let long = format!(r#"{{"k":"log","m":"{}"}}"#, "a".repeat(MAX_TEXT));
        for text in [
            "",
            "null",
            "[]",
            r#"{"k":"control"}"#,
            r#"{"k":"sample","t":-1,"d":10,"s":1}"#,
            r#"{"k":"sample","t":null,"d":10,"s":1}"#,
            r#"{"k":"sample","t":1e999,"d":10,"s":1}"#,
            r#"{"k":"sample","t":"1","d":10,"s":1}"#,
            r#"{"k":"sample","t":1,"d":10,"s":4}"#,
            r#"{"k":"sample","t":1,"d":10,"s":1,"r":0}"#,
            r#"{"k":"sample","t":1,"d":10,"s":1,"r":-2}"#,
            r#"{"k":"sample","t":1,"d":10,"s":1,"r":1e9}"#,
            long.as_str(),
        ] {
            assert_eq!(PageMessage::read(text), None, "{text}");
        }
    }

    /// F526: a sound that is none leaves the position readable.
    #[test]
    fn an_odd_sound_is_not_said() {
        for odd in [
            r#""v":-1,"m":false"#,
            r#""v":101,"m":false"#,
            r#""v":null,"m":false"#,
            r#""v":50,"m":null"#,
            r#""v":50"#,
        ] {
            let text = format!(r#"{{"k":"sample","t":1,"d":10,"s":1,{odd}}}"#);
            let Some(PlayerEvent::Sample(sample)) = event(&text) else {
                panic!("{odd}");
            };
            assert_eq!(sample.sound, None, "{odd}");
        }
    }

    #[test]
    fn numbers_and_texts_are_bounded() {
        let far = event(r#"{"k":"sample","t":1e300,"d":1e300,"s":1}"#);
        let Some(PlayerEvent::Sample(sample)) = far else {
            panic!("{far:?}");
        };
        assert_eq!(sample.position, FURTHEST);
        assert_eq!(sample.duration, Some(FURTHEST));
        assert_eq!(sample.speed, 100);
        // Unknown lengths, and an odd one, leave the position readable.
        for unknown in ["0", "null", "-5"] {
            let text = format!(r#"{{"k":"ready","d":{unknown}}}"#);
            assert_eq!(event(&text), Some(PlayerEvent::Ready { duration: None }));
        }
        let text = format!(r#"{{"k":"log","m":"a\n\u0007{}"}}"#, "b".repeat(400));
        let Some(PageMessage::Log(line)) = PageMessage::read(&text) else {
            panic!("log");
        };
        assert_eq!(line.chars().count(), MAX_LOG);
        assert!(line.starts_with("ab"));
    }
}
