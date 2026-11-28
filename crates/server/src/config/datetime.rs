//! Conversion entre les dates TOML (fin d'un bannissement) et les instants
//! du protocole, en UTC, sans dépendance.

use disvoice_protocol::Timestamp;
use toml_edit::{Date, Datetime, Offset, Time};

const SECONDS_PER_DAY: i64 = 86_400;
const NANOS_PER_MILLI: u32 = 1_000_000;

/// Instant d'une date TOML complète avec fuseau (`2026-12-05T18:00:00Z`).
pub(crate) fn to_timestamp(datetime: &Datetime) -> Result<Timestamp, &'static str> {
    let incomplete =
        "date et heure complètes avec fuseau attendues, par exemple 2026-12-05T18:00:00Z";
    let (Some(date), Some(time), Some(offset)) = (datetime.date, datetime.time, datetime.offset)
    else {
        return Err(incomplete);
    };
    let offset_minutes = match offset {
        Offset::Z => 0,
        Offset::Custom { minutes } => i64::from(minutes),
    };
    let days = days_from_civil(
        i64::from(date.year),
        i64::from(date.month),
        i64::from(date.day),
    );
    let seconds = days * SECONDS_PER_DAY
        + i64::from(time.hour) * 3600
        + i64::from(time.minute) * 60
        + i64::from(time.second.unwrap_or(0))
        - offset_minutes * 60;
    let millis = i64::from(time.nanosecond.unwrap_or(0) / NANOS_PER_MILLI);
    Ok(Timestamp(seconds * 1000 + millis))
}

/// Date TOML en UTC d'un instant ; les millisecondes ne sont écrites que si
/// elles ne sont pas nulles.
pub(crate) fn from_timestamp(timestamp: Timestamp) -> Datetime {
    let seconds = timestamp.0.div_euclid(1000);
    let millis = timestamp.0.rem_euclid(1000);
    let (year, month, day) = civil_from_days(seconds.div_euclid(SECONDS_PER_DAY));
    let in_day = seconds.rem_euclid(SECONDS_PER_DAY);
    let nanosecond = u32::try_from(millis).unwrap_or(0) * NANOS_PER_MILLI;
    Datetime {
        date: Some(Date {
            year: u16::try_from(year).unwrap_or(9999),
            month,
            day,
        }),
        time: Some(Time {
            hour: small(in_day / 3600),
            minute: small(in_day % 3600 / 60),
            second: Some(small(in_day % 60)),
            nanosecond: (nanosecond != 0).then_some(nanosecond),
        }),
        offset: Some(Offset::Z),
    }
}

/// Valeur déjà bornée (heure, minute, seconde, mois, jour).
fn small(value: i64) -> u8 {
    u8::try_from(value).unwrap_or(0)
}

/// Jours depuis le 1er janvier 1970 (algorithme de H. Hinnant).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Année, mois et jour d'un nombre de jours depuis 1970.
fn civil_from_days(days: i64) -> (i64, u8, u8) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, small(month), small(day))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_instants_convert_both_ways() {
        let cases = [
            ("1970-01-01T00:00:00Z", 0),
            ("2026-12-05T18:00:00Z", 1_796_493_600_000),
            ("2000-02-29T12:30:15.25Z", 951_827_415_250),
        ];
        for (text, millis) in cases {
            let datetime: Datetime = text.parse().unwrap();
            assert_eq!(to_timestamp(&datetime), Ok(Timestamp(millis)), "{text}");
            assert_eq!(from_timestamp(Timestamp(millis)).to_string(), text);
        }
    }

    #[test]
    fn offsets_are_applied_and_incomplete_dates_refused() {
        let paris: Datetime = "2026-12-05T19:00:00+01:00".parse().unwrap();
        assert_eq!(to_timestamp(&paris), Ok(Timestamp(1_796_493_600_000)));
        for incomplete in ["2026-12-05", "2026-12-05T18:00:00", "18:00:00"] {
            let datetime: Datetime = incomplete.parse().unwrap();
            assert!(to_timestamp(&datetime).is_err(), "{incomplete}");
        }
    }
}
