//! How long ago a member was seen (F586): pure rule, in the time zone of the
//! screen for what counts in days.

use chrono::{DateTime, Utc};
use disvoice_protocol::Timestamp;

use super::time::TimeZoneChoice;
use crate::i18n::Ago;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
/// Under half a day, hours say more than "yesterday".
const HALF_A_DAY: i64 = 12 * HOUR;

/// From `then` to `now`; `None` for a date that is not one. A date ahead of
/// ours is "just now": the clocks are not the same.
pub(crate) fn ago(then: Timestamp, now: Timestamp, zone: TimeZoneChoice) -> Option<Ago> {
    let day = |date: Timestamp| {
        let utc = DateTime::<Utc>::from_timestamp_millis(date.0)?;
        Some(zone.local(utc).date())
    };
    let days = (day(now)? - day(then)?).num_days();
    let seconds = now.0.saturating_sub(then.0) / 1_000;
    Some(if seconds < MINUTE {
        Ago::Now
    } else if seconds < HOUR {
        Ago::Minutes(seconds / MINUTE)
    } else if seconds < HALF_A_DAY || days < 1 {
        Ago::Hours(seconds / HOUR)
    } else {
        match days {
            1 => Ago::Yesterday,
            2..=6 => Ago::Days(days),
            7..=29 => Ago::Weeks(days / 7),
            // Twelve months of thirty days are not a year yet.
            30..=364 => Ago::Months((days / 30).min(11)),
            _ => Ago::Years(days / 365),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 27/11/2026 14:00 UTC.
    const NOW: i64 = 1_795_788_000;
    const DAY: i64 = 24 * HOUR;

    fn seen(seconds: i64) -> Ago {
        let then = Timestamp((NOW - seconds) * 1_000);
        ago(then, Timestamp(NOW * 1_000), TimeZoneChoice::Fixed(0)).unwrap()
    }

    #[test]
    fn each_unit_starts_where_the_former_ends() {
        let cases = [
            (-90, Ago::Now),
            (59, Ago::Now),
            (60, Ago::Minutes(1)),
            (HOUR - 1, Ago::Minutes(59)),
            (HOUR, Ago::Hours(1)),
            (14 * HOUR, Ago::Hours(14)),
            (14 * HOUR + 1, Ago::Yesterday),
            (38 * HOUR, Ago::Yesterday),
            (38 * HOUR + 1, Ago::Days(2)),
            (6 * DAY, Ago::Days(6)),
            (7 * DAY, Ago::Weeks(1)),
            (29 * DAY, Ago::Weeks(4)),
            (30 * DAY, Ago::Months(1)),
            (364 * DAY, Ago::Months(11)),
            (365 * DAY, Ago::Years(1)),
            (800 * DAY, Ago::Years(2)),
        ];
        for (seconds, expected) in cases {
            assert_eq!(seen(seconds), expected, "{seconds}");
        }
    }

    /// Midnight just passed: a departure of the evening is told in hours.
    #[test]
    fn yesterday_starts_after_half_a_day() {
        // 00:30: two hours earlier is the day before.
        let now = Timestamp((NOW + 10 * HOUR + 30 * MINUTE) * 1_000);
        let before = |hours: i64| Timestamp(now.0 - hours * HOUR * 1_000);
        let utc = TimeZoneChoice::Fixed(0);
        assert_eq!(ago(before(2), now, utc), Some(Ago::Hours(2)));
        assert_eq!(ago(before(13), now, utc), Some(Ago::Yesterday));
    }

    /// The days are those of the screen.
    #[test]
    fn the_day_is_the_one_of_the_time_zone() {
        let then = Timestamp((NOW - 13 * HOUR) * 1_000);
        let now = Timestamp(NOW * 1_000);
        let there = |offset| ago(then, now, TimeZoneChoice::Fixed(offset));
        assert_eq!(there(0), Some(Ago::Hours(13)));
        assert_eq!(there(-3_600 * 5), Some(Ago::Yesterday));
        assert_eq!(
            ago(Timestamp(i64::MAX), now, TimeZoneChoice::Fixed(0)),
            None
        );
    }
}
