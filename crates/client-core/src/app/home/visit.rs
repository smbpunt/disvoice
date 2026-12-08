//! Dernière visite (F167) : le jour et l'heure du passage précédent, vus
//! depuis le lancement. Le catalogue en fait la phrase « Depuis votre
//! dernier passage · {jour}, {heure} ».

use chrono::{DateTime, Datelike as _, NaiveDate, Timelike as _, Utc, Weekday};
use disvoice_protocol::Timestamp;

use super::super::time::TimeZoneChoice;

/// Au-delà de ce nombre de jours, la date remplace le nom du jour.
const NAMED_DAYS: i64 = 6;

/// Jour de la dernière visite, vu depuis aujourd'hui.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VisitDay {
    /// Aujourd'hui (ou plus tard, si l'horloge a reculé).
    Today,
    /// Hier.
    Yesterday,
    /// Il y a deux à six jours : le nom du jour (à sept, ce serait celui
    /// d'aujourd'hui).
    Weekday(Weekday),
    /// Plus loin : la date.
    Date(NaiveDate),
}

/// Jour et heure de la dernière visite, dans le fuseau d'affichage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LastVisit {
    /// Jour, relatif au lancement.
    pub(crate) day: VisitDay,
    /// Heure, de 0 à 23.
    pub(crate) hour: u32,
    /// Minute.
    pub(crate) minute: u32,
}

/// Dernière visite `previous` vue depuis `now`, dans le fuseau `zone` ;
/// `None` pour un instant impossible à afficher.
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

    /// Mardi 1er décembre 2026, 21:40 UTC.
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

    /// F167, F188 : aujourd'hui, hier, six jours ; sept et huit, la date ; en français
    /// (« 21 h 40 ») et en anglais (« 9:40 PM »).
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

    /// Le jour se compte en dates du fuseau, pas en tranches de 24 h ; une
    /// horloge qui a reculé donne « aujourd'hui ».
    #[test]
    fn days_follow_the_calendar_of_the_zone() {
        // 21:40 puis 00:10 le lendemain : « hier », moins de 3 h après.
        assert_eq!(
            last_visit(
                Timestamp(TUESDAY),
                Timestamp(TUESDAY + 2 * HOUR + 30 * 60_000),
                TimeZoneChoice::Fixed(0)
            )
            .map(|visit| visit.day),
            Some(VisitDay::Yesterday)
        );
        // Le même instant à UTC+3 tombe le mercredi à 00:40 : même jour.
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

    /// Minuit et midi s'écrivent 12 AM et 12 PM en anglais, 0 h en français.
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
