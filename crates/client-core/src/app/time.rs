//! Display of message dates and times (F31) and of ends of
//! bans; timestamp of the log export name (F148).

use chrono::{DateTime, FixedOffset, Local, NaiveDateTime, Utc};
use disvoice_protocol::Timestamp;

use crate::i18n::{FormatText, Lang};

/// Time zone in which to display the dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeZoneChoice {
    /// System time zone (daylight saving time included).
    Local,
    /// Fixed offset from UTC, in seconds (tests, settings).
    Fixed(i32),
}

impl TimeZoneChoice {
    /// Date and time of an instant in the interface language:
    /// `27/11/2026 14:05` in French, `11/27/2026 2:05 PM` in English
    /// (F188).
    pub(crate) fn format_in(self, timestamp: Timestamp, lang: Lang) -> String {
        let Some(utc) = DateTime::<Utc>::from_timestamp_millis(timestamp.0) else {
            return FormatText::UnknownDate.text(lang).to_owned();
        };
        self.render(utc, FormatText::DateTimePattern.text(lang))
    }

    /// The same date in French, as the module's tests
    /// check it.
    #[cfg(test)]
    fn format(self, timestamp: Timestamp) -> String {
        self.format_in(timestamp, Lang::Fr)
    }

    /// Instant in the format `YYYYMMDD-HHMMSS`, for a file name (F148).
    pub(crate) fn file_stamp(self, utc: DateTime<Utc>) -> String {
        self.render(utc, "%Y%m%d-%H%M%S")
    }

    /// Date and time of an instant in this time zone, for day
    /// calculations (last visit, F167).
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

    /// F188: the date follows the language.
    #[test]
    fn formats_follow_the_language() {
        let instant = Timestamp(1_795_784_709_000);
        let utc = TimeZoneChoice::Fixed(0);
        assert_eq!(utc.format_in(instant, Lang::Fr), "27/11/2026 13:05");
        assert_eq!(utc.format_in(instant, Lang::En), "11/27/2026 1:05 PM");
        assert_eq!(utc.format_in(Timestamp(i64::MAX), Lang::En), "unknown date");
    }

    /// F148: timestamp of the export name, in the chosen time zone.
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
