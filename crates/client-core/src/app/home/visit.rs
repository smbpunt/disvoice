//! Last visit (F167): the day and time of the previous visit, seen
//! from the launch. The catalog turns it into the sentence "Since your
//! last visit · {day}, {time}".

use chrono::{DateTime, Datelike as _, NaiveDate, Timelike as _, Utc, Weekday};
use disvoice_protocol::Timestamp;

use super::super::time::TimeZoneChoice;

/// Beyond this number of days, the date replaces the day name.
const NAMED_DAYS: i64 = 6;

/// Day of the last visit, seen from today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VisitDay {
    /// Today (or later, if the clock went back).
    Today,
    /// Hier.
    Yesterday,
    /// Two to six days ago: the day name (at seven, it would be that
    /// of today).
    Weekday(Weekday),
    /// Further: the date.
    Date(NaiveDate),
}

/// Day and time of the last visit, in the display time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LastVisit {
    /// Day, relative to the launch.
    pub(crate) day: VisitDay,
    /// Time, from 0 to 23.
    pub(crate) hour: u32,
    /// Minute.
    pub(crate) minute: u32,
}

/// Last visit `previous` seen from `now`, in the time zone `zone`;
/// `None` for an instant impossible to display.
pub(crate) fn last_visit(
    previous: Timestamp,
    now: Timestamp,
    zone: TimeZoneChoice,
) -> Option<LastVisit> {
    let previous = zone.local(DateTime::<Utc>::from_timestamp_millis(previous.0)?);
    let now = zone.local(DateTime::<Utc>::from_timestamp_millis(now.0)?);
    let days = (now.date() - previous.date()).num_days();
    let day = match days {
        ..=0 => VisitDay::Today,
        1 => VisitDay::Yesterday,
        2..=NAMED_DAYS => VisitDay::Weekday(previous.date().weekday()),
        _ => VisitDay::Date(previous.date()),
    };
    Some(LastVisit {
        day,
        hour: previous.hour(),
        minute: previous.minute(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, WelcomeText};

    /// Tuesday 1 December 2026, 21:40 UTC.
    const TUESDAY: i64 = 1_796_161_200_000;
    const HOUR: i64 = 3_600_000;
    const DAY: i64 = 24 * HOUR;

    fn phrase(previous: i64, now: i64, lang: Lang) -> String {
        let visit = last_visit(
            Timestamp(previous),
            Timestamp(now),
            TimeZoneChoice::Fixed(0),
        );
        WelcomeText::LastVisit(visit.expect("instant affichable")).text(lang)
    }

    #[test]
    fn the_reference_instant_is_a_tuesday_evening() {
        let utc = DateTime::<Utc>::from_timestamp_millis(TUESDAY).unwrap();
        assert_eq!(
            utc.format("%A %d/%m/%Y %H:%M").to_string(),
            "Tuesday 01/12/2026 21:40"
        );
    }

    /// F167, F188: today, yesterday, six days; seven and eight, the date; in French
    /// ("21 h 40") and in English ("9:40 PM").
    #[test]
    fn the_last_visit_reads_as_a_day_and_an_hour() {
        let cases = [
            (TUESDAY + HOUR, "aujourd'hui", "today"),
            (TUESDAY + DAY, "hier", "yesterday"),
            (TUESDAY + 6 * DAY, "mardi", "Tuesday"),
            (TUESDAY + 7 * DAY, "01/12/2026", "12/01/2026"),
            (TUESDAY + 8 * DAY, "01/12/2026", "12/01/2026"),
        ];
        for (now, fr, en) in cases {
            assert_eq!(
                phrase(TUESDAY, now, Lang::Fr),
                format!("Depuis votre dernier passage · {fr}, 21 h 40")
            );
            assert_eq!(
                phrase(TUESDAY, now, Lang::En),
                format!("Since your last visit · {en}, 9:40 PM")
            );
        }
    }

    /// The day is counted in time zone dates, not in 24-hour slices; a
    /// clock that went back gives "today".
    #[test]
    fn days_follow_the_calendar_of_the_zone() {
        // 21:40 then 00:10 the next day: "yesterday", less than 3 h after.
        assert_eq!(
            last_visit(
                Timestamp(TUESDAY),
                Timestamp(TUESDAY + 2 * HOUR + 30 * 60_000),
                TimeZoneChoice::Fixed(0)
            )
            .map(|visit| visit.day),
            Some(VisitDay::Yesterday)
        );
        // The same instant at UTC+3 falls on Wednesday at 00:40: same day.
        let shifted = last_visit(
            Timestamp(TUESDAY),
            Timestamp(TUESDAY + 2 * HOUR + 30 * 60_000),
            TimeZoneChoice::Fixed(3 * 3600),
        );
        assert_eq!(
            shifted,
            Some(LastVisit {
                day: VisitDay::Today,
                hour: 0,
                minute: 40
            })
        );
        assert_eq!(
            last_visit(
                Timestamp(TUESDAY),
                Timestamp(TUESDAY - DAY),
                TimeZoneChoice::Fixed(0)
            )
            .map(|visit| visit.day),
            Some(VisitDay::Today)
        );
        assert_eq!(
            last_visit(
                Timestamp(i64::MAX),
                Timestamp(TUESDAY),
                TimeZoneChoice::Fixed(0)
            ),
            None
        );
    }

    /// Midnight and noon are written 12 AM and 12 PM in English, 0 h in French.
    #[test]
    fn midnight_and_noon_read_well() {
        let midnight = TUESDAY - 21 * HOUR - 40 * 60_000;
        assert_eq!(
            phrase(midnight, TUESDAY, Lang::En),
            "Since your last visit · today, 12:00 AM"
        );
        assert_eq!(
            phrase(midnight + 12 * HOUR, TUESDAY, Lang::En),
            "Since your last visit · today, 12:00 PM"
        );
        assert_eq!(
            phrase(midnight + 5 * 60_000, TUESDAY, Lang::Fr),
            "Depuis votre dernier passage · aujourd'hui, 0 h 05"
        );
    }
}
