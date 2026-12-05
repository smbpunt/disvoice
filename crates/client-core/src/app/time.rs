//! Affichage des dates et heures des messages (F31) et des fins de
//! bannissement ; horodatage du nom de l'export des journaux (F148).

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
        self.render(utc, "%d/%m/%Y %H:%M")
    }

    /// Instant au format `AAAAMMJJ-HHMMSS`, pour un nom de fichier (F148).
    pub(crate) fn file_stamp(self, utc: DateTime<Utc>) -> String {
        self.render(utc, "%Y%m%d-%H%M%S")
    }

    fn render(self, utc: DateTime<Utc>, pattern: &str) -> String {
        match self {
            Self::Local => utc.with_timezone(&Local).format(pattern).to_string(),
            Self::Fixed(seconds) => match FixedOffset::east_opt(seconds) {
                Some(offset) => utc.with_timezone(&offset).format(pattern).to_string(),
                None => utc.format(pattern).to_string(),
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

    /// F148 : horodatage du nom de l'export, dans le fuseau choisi.
    #[test]
    fn file_stamp_has_date_and_second() {
        let instant = DateTime::<Utc>::from_timestamp_millis(1_795_784_709_000).unwrap();
        assert_eq!(
            TimeZoneChoice::Fixed(0).file_stamp(instant),
            "20261127-130509"
        );
        assert_eq!(
            TimeZoneChoice::Fixed(3600).file_stamp(instant),
            "20261127-140509"
        );
    }
}
