//! Valeurs numériques bornées et durées.

use serde::{Deserialize, Serialize};

use crate::constants::{DEFAULT_BITRATE_KBPS, MAX_BAN_SECONDS, MAX_BITRATE_KBPS, MIN_BITRATE_KBPS};
use crate::error::ValidationError;

/// Débit audio d'un canal vocal, en kbit/s, entre 32 et 128 (F26).
/// En JSON : un entier (ex. `64`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct Bitrate(u32);

impl Bitrate {
    /// Débit par défaut : 64 kbit/s.
    pub const DEFAULT: Bitrate = Bitrate(DEFAULT_BITRATE_KBPS);

    /// Valide et construit un débit en kbit/s.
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

    /// Débit en kbit/s.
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

/// Position d'affichage d'une catégorie ou d'un canal parmi ses voisins
/// (0 = premier). En JSON : un entier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Position(pub u32);

/// Instant UTC en millisecondes depuis l'époque Unix. En JSON : un entier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Timestamp(pub i64);

impl Timestamp {
    /// Instant décalé de `seconds` secondes (saturé en cas de débordement).
    pub fn plus_seconds(self, seconds: u64) -> Timestamp {
        let millis = i64::try_from(seconds.saturating_mul(1000)).unwrap_or(i64::MAX);
        Timestamp(self.0.saturating_add(millis))
    }
}

/// Numéro de requête choisi par le client, renvoyé tel quel dans les erreurs
/// pour les relier à la requête fautive. En JSON : un entier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RequestId(pub u32);

/// Durée d'un bannissement temporaire, en secondes, de 1 à `MAX_BAN_SECONDS`.
/// En JSON : un entier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64", into = "u64")]
pub struct BanSeconds(u64);

impl BanSeconds {
    /// Valide et construit la durée.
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

    /// Durée en secondes.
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

/// Durée d'un bannissement demandé par un admin (F41).
///
/// En JSON : `{"kind":"permanent"}` ou `{"kind":"temporary","seconds":3600}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BanDuration {
    /// Bannissement définitif.
    Permanent,
    /// Bannissement temporaire.
    Temporary {
        /// Durée du bannissement.
        seconds: BanSeconds,
    },
}

impl BanDuration {
    /// Fin du bannissement s'il commence à `now`.
    pub fn expiry_from(self, now: Timestamp) -> BanExpiry {
        match self {
            BanDuration::Permanent => BanExpiry::Permanent,
            BanDuration::Temporary { seconds } => BanExpiry::Until {
                at: now.plus_seconds(seconds.get()),
            },
        }
    }
}

/// Fin d'un bannissement en cours.
///
/// En JSON : `{"kind":"permanent"}` ou `{"kind":"until","at":1764250000000}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BanExpiry {
    /// Le bannissement ne finit jamais.
    Permanent,
    /// Le bannissement finit à cet instant.
    Until {
        /// Instant de fin.
        at: Timestamp,
    },
}

impl BanExpiry {
    /// Le bannissement est-il encore actif à `now` ?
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
