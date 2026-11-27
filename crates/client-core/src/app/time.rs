//! Affichage des dates et heures des messages (F31) et des fins de
//! bannissement.

use chrono::{DateTime, FixedOffset, Local, Utc};
use disvoice_protocol::Timestamp;

/// Fuseau dans lequel afficher les dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeZoneChoice {
    /// Fuseau du système (heure d'été comprise).
    Local,
    /// Décalage fixe par rapport à UTC, en secondes (tests, réglages).
    Fixed(i32),
}

impl TimeZoneChoice {
    /// Date et heure d'un instant, au format `27/11/2026 14:05`.
    pub(crate) fn format(self, timestamp: Timestamp) -> String {
        let Some(utc) = DateTime::<Utc>::from_timestamp_millis(timestamp.0) else {
            return "date inconnue".to_owned();
        };
        const PATTERN: &str = "%d/%m/%Y %H:%M";
        match self {
            Self::Local => utc.with_timezone(&Local).format(PATTERN).to_string(),
            Self::Fixed(seconds) => match FixedOffset::east_opt(seconds) {
                Some(offset) => utc.with_timezone(&offset).format(PATTERN).to_string(),
                None => utc.format(PATTERN).to_string(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_day_and_minute_in_the_chosen_zone() {
        // 27/11/2026 13:05:09 UTC.
        let instant = Timestamp(1_795_784_709_000);
        assert_eq!(TimeZoneChoice::Fixed(0).format(instant), "27/11/2026 13:05");
        assert_eq!(
            TimeZoneChoice::Fixed(3600).format(instant),
            "27/11/2026 14:05"
        );
        assert_eq!(
            TimeZoneChoice::Fixed(0).format(Timestamp(i64::MAX)),
            "date inconnue"
        );
    }
}
