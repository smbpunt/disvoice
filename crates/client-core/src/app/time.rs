//! Affichage des dates et heures des messages (F31) et des fins de
//! bannissement ; horodatage du nom de l'export des journaux (F148).

use chrono::{DateTime, FixedOffset, Local, NaiveDateTime, Utc};
use disvoice_protocol::Timestamp;

use crate::i18n::{FormatText, Lang};

/// Fuseau dans lequel afficher les dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeZoneChoice {
    /// Fuseau du système (heure d'été comprise).
    Local,
    /// Décalage fixe par rapport à UTC, en secondes (tests, réglages).
    Fixed(i32),
}

impl TimeZoneChoice {
    /// Date et heure d'un instant dans la langue de l'interface :
    /// `27/11/2026 14:05` en français, `11/27/2026 2:05 PM` en anglais
    /// (F188).
    pub(crate) fn format_in(self, timestamp: Timestamp, lang: Lang) -> String {
        let Some(utc) = DateTime::<Utc>::from_timestamp_millis(timestamp.0) else {
            return FormatText::UnknownDate.text(lang).to_owned();
        };
        self.render(utc, FormatText::DateTimePattern.text(lang))
    }

    /// La même date en français, telle que les tests du module la
    /// vérifient.
    #[cfg(test)]
    fn format(self, timestamp: Timestamp) -> String {
        self.format_in(timestamp, Lang::Fr)
    }

    /// Instant au format `AAAAMMJJ-HHMMSS`, pour un nom de fichier (F148).
    pub(crate) fn file_stamp(self, utc: DateTime<Utc>) -> String {
        self.render(utc, "%Y%m%d-%H%M%S")
    }

    /// Date et heure d'un instant dans ce fuseau, pour les calculs de jour
    /// (dernière visite, F167).
    pub(crate) fn local(self, utc: DateTime<Utc>) -> NaiveDateTime {
        match self {
            Self::Local => utc.with_timezone(&Local).naive_local(),
            Self::Fixed(seconds) => match FixedOffset::east_opt(seconds) {
                Some(offset) => utc.with_timezone(&offset).naive_local(),
                None => utc.naive_utc(),
            },
        }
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

    /// F188 : la date suit la langue.
    #[test]
    fn formats_follow_the_language() {
        let instant = Timestamp(1_795_784_709_000);
        let utc = TimeZoneChoice::Fixed(0);
        assert_eq!(utc.format_in(instant, Lang::Fr), "27/11/2026 13:05");
        assert_eq!(utc.format_in(instant, Lang::En), "11/27/2026 1:05 PM");
        assert_eq!(utc.format_in(Timestamp(i64::MAX), Lang::En), "unknown date");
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
