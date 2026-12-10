//! Bounded numeric values and durations.

use serde::{Deserialize, Serialize};

use crate::constants::{DEFAULT_BITRATE_KBPS, MAX_BAN_SECONDS, MAX_BITRATE_KBPS, MIN_BITRATE_KBPS};
use crate::error::ValidationError;

/// Audio bitrate of a voice channel, in kbit/s, between 32 and 128 (F26).
/// In JSON: an integer (e.g. `64`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct Bitrate(u32);

impl Bitrate {
    /// Default bitrate: 64 kbit/s.
    pub const DEFAULT: Bitrate = Bitrate(DEFAULT_BITRATE_KBPS);

    /// Validates and builds a bitrate in kbit/s.
    pub fn from_kbps(kbps: u32) -> Result<Self, ValidationError> {
        if (MIN_BITRATE_KBPS..=MAX_BITRATE_KBPS).contains(&kbps) {
            Ok(Self(kbps))
        } else {
            Err(ValidationError::OutOfRange {
                field: "bitrate",
                min: MIN_BITRATE_KBPS.into(),
                max: MAX_BITRATE_KBPS.into(),
                actual: kbps.into(),
            })
        }
    }

    /// Bitrate in kbit/s.
    pub fn kbps(self) -> u32 {
        self.0
    }
}

impl TryFrom<u32> for Bitrate {
    type Error = ValidationError;
    fn try_from(kbps: u32) -> Result<Self, Self::Error> {
        Self::from_kbps(kbps)
    }
}

impl From<Bitrate> for u32 {
    fn from(bitrate: Bitrate) -> u32 {
        bitrate.0
    }
}

/// Display position of a category or channel among its siblings
/// (0 = first). In JSON: an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Position(pub u32);

/// UTC instant in milliseconds since the Unix epoch. In JSON: an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Timestamp(pub i64);

impl Timestamp {
    /// Instant shifted by `seconds` seconds (saturating on overflow).
    pub fn plus_seconds(self, seconds: u64) -> Timestamp {
        let millis = i64::try_from(seconds.saturating_mul(1000)).unwrap_or(i64::MAX);
        Timestamp(self.0.saturating_add(millis))
    }
}

/// Request number chosen by the client, returned as is in errors to link
/// them to the faulty request. In JSON: an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RequestId(pub u32);

/// Duration of a temporary ban, in seconds, from 1 to `MAX_BAN_SECONDS`.
/// In JSON: an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64", into = "u64")]
pub struct BanSeconds(u64);

impl BanSeconds {
    /// Validates and builds the duration.
    pub fn new(seconds: u64) -> Result<Self, ValidationError> {
        if (1..=MAX_BAN_SECONDS).contains(&seconds) {
            Ok(Self(seconds))
        } else {
            Err(ValidationError::OutOfRange {
                field: "seconds",
                min: 1,
                max: MAX_BAN_SECONDS,
                actual: seconds,
            })
        }
    }

    /// Duration in seconds.
    pub fn get(self) -> u64 {
        self.0
    }
}

impl TryFrom<u64> for BanSeconds {
    type Error = ValidationError;
    fn try_from(seconds: u64) -> Result<Self, Self::Error> {
        Self::new(seconds)
    }
}

impl From<BanSeconds> for u64 {
    fn from(seconds: BanSeconds) -> u64 {
        seconds.0
    }
}

/// Duration of a ban requested by an admin (F41).
///
/// In JSON: `{"kind":"permanent"}` or `{"kind":"temporary","seconds":3600}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BanDuration {
    /// Permanent ban.
    Permanent,
    /// Temporary ban.
    Temporary {
        /// Duration of the ban.
        seconds: BanSeconds,
    },
}

impl BanDuration {
    /// End of the ban if it starts at `now`.
    pub fn expiry_from(self, now: Timestamp) -> BanExpiry {
        match self {
            BanDuration::Permanent => BanExpiry::Permanent,
            BanDuration::Temporary { seconds } => BanExpiry::Until {
                at: now.plus_seconds(seconds.get()),
            },
        }
    }
}

/// End of an ongoing ban.
///
/// In JSON: `{"kind":"permanent"}` or `{"kind":"until","at":1764250000000}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BanExpiry {
    /// The ban never ends.
    Permanent,
    /// The ban ends at this instant.
    Until {
        /// End instant.
        at: Timestamp,
    },
}

impl BanExpiry {
    /// Is the ban still active at `now`?
    pub fn is_active_at(self, now: Timestamp) -> bool {
        match self {
            BanExpiry::Permanent => true,
            BanExpiry::Until { at } => now < at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitrate_bounds() {
        assert!(Bitrate::from_kbps(31).is_err());
        assert!(Bitrate::from_kbps(32).is_ok());
        assert!(Bitrate::from_kbps(128).is_ok());
        assert!(Bitrate::from_kbps(129).is_err());
        assert_eq!(Bitrate::DEFAULT.kbps(), 64);
        assert!(serde_json::from_str::<Bitrate>("200").is_err());
        assert_eq!(serde_json::to_string(&Bitrate::DEFAULT).unwrap(), "64");
    }

    #[test]
    fn ban_duration_validation() {
        assert!(BanSeconds::new(0).is_err());
        assert!(BanSeconds::new(MAX_BAN_SECONDS + 1).is_err());
        let json = r#"{"kind":"temporary","seconds":0}"#;
        assert!(serde_json::from_str::<BanDuration>(json).is_err());
        let json = r#"{"kind":"temporary","seconds":60}"#;
        assert_eq!(
            serde_json::from_str::<BanDuration>(json).unwrap(),
            BanDuration::Temporary {
                seconds: BanSeconds::new(60).unwrap()
            }
        );
    }

    #[test]
    fn ban_expiry_activity() {
        let now = Timestamp(1_000_000);
        let duration = BanDuration::Temporary {
            seconds: BanSeconds::new(60).unwrap(),
        };
        let expiry = duration.expiry_from(now);
        assert_eq!(
            expiry,
            BanExpiry::Until {
                at: Timestamp(1_060_000)
            }
        );
        assert!(expiry.is_active_at(Timestamp(1_059_999)));
        assert!(!expiry.is_active_at(Timestamp(1_060_000)));
        assert!(
            BanDuration::Permanent
                .expiry_from(now)
                .is_active_at(Timestamp(i64::MAX))
        );
    }
}
