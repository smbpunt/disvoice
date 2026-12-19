//! Calendar date and time of a timestamp, in UTC, as pure logic: for the
//! texts that print a date without the client's formatting (the
//! administration tools, the command line).

use disvoice_protocol::Timestamp;

/// Date and time of a timestamp in UTC, to the minute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcDateTime {
    /// Year (proleptic Gregorian calendar).
    pub year: i64,
    /// Month, 1 to 12.
    pub month: i64,
    /// Day of the month, 1 to 31.
    pub day: i64,
    /// Hour, 0 to 23.
    pub hour: i64,
    /// Minute, 0 to 59.
    pub minute: i64,
}

impl UtcDateTime {
    /// Date and time of `timestamp` (milliseconds since 1970), in UTC.
    pub fn of(timestamp: Timestamp) -> Self {
        let seconds = timestamp.0.div_euclid(1000);
        let (days, of_day) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
        // Days → civil date (H. Hinnant's algorithm).
        let shifted = days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_index = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month_index + 2) / 5 + 1;
        let month = if month_index < 10 {
            month_index + 3
        } else {
            month_index - 9
        };
        Self {
            year: year_of_era + era * 400 + i64::from(month <= 2),
            month,
            day,
            hour: of_day / 3600,
            minute: of_day % 3600 / 60,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: i64) -> (i64, i64, i64, i64, i64) {
        let date = UtcDateTime::of(Timestamp(millis));
        (date.year, date.month, date.day, date.hour, date.minute)
    }

    #[test]
    fn timestamps_are_read_in_utc() {
        assert_eq!(at(0), (1970, 1, 1, 0, 0));
        assert_eq!(at(951_782_400_000), (2000, 2, 29, 0, 0));
        assert_eq!(at(1_795_804_200_000), (2026, 11, 27, 18, 30));
        assert_eq!(at(-1), (1969, 12, 31, 23, 59));
    }
}
