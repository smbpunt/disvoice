//! F267: a closed banner stays hidden 7 days, unless the threshold changes.

use disvoice_protocol::{AlertPercent, NearLimit, Percent, StorageAlert, Timestamp};

use super::*;

const CLOSED_AT: Timestamp = Timestamp(1_800_000_000_000);

fn threshold(percent: u64) -> AlertPercent {
    AlertPercent::new(percent).unwrap()
}

fn near(percent: u64) -> StorageAlert {
    StorageAlert::NearLimit(
        NearLimit::new(Some(Percent::new(95).unwrap()), None, threshold(percent)).unwrap(),
    )
}

fn closed(percent: u64) -> Option<AlertClosed> {
    Some(AlertClosed {
        at: CLOSED_AT,
        threshold: threshold(percent),
    })
}

fn after(millis: i64) -> Timestamp {
    Timestamp(CLOSED_AT.0 + millis)
}

#[test]
fn a_closed_banner_stays_hidden_seven_days() {
    assert!(banner_shown(near(80), None, CLOSED_AT));
    assert!(!banner_shown(near(80), closed(80), CLOSED_AT));
    assert!(!banner_shown(
        near(80),
        closed(80),
        after(HIDDEN_FOR_MILLIS - 1)
    ));
    assert!(banner_shown(near(80), closed(80), after(HIDDEN_FOR_MILLIS)));
    assert!(banner_shown(
        near(80),
        closed(80),
        after(HIDDEN_FOR_MILLIS + 1)
    ));
}

#[test]
fn a_new_threshold_shows_the_banner_again() {
    assert!(banner_shown(near(81), closed(80), after(1)));
    assert!(banner_shown(near(79), closed(80), after(1)));
    assert!(!banner_shown(near(80), closed(80), after(1)));
}

/// Simplest rule: the closing is kept while the alert is away, so an
/// alert back within the 7 days, under the same threshold, stays hidden.
#[test]
fn no_banner_without_an_alert_and_a_returning_one_stays_closed() {
    assert!(!banner_shown(StorageAlert::None, None, CLOSED_AT));
    assert!(!banner_shown(StorageAlert::None, closed(80), after(1)));
    assert!(!banner_shown(near(80), closed(80), after(2)));
}

/// A clock set back before the closing does not hide the banner for ever.
#[test]
fn a_date_before_the_closing_shows_the_banner() {
    assert!(banner_shown(near(80), closed(80), after(-1)));
}

/// Each server keeps its own closing; those no longer in force go.
#[test]
fn closings_are_kept_per_server() {
    let mut closings = AlertClosings::new();
    close(&mut closings, "alpha:7000".into(), threshold(80), CLOSED_AT);
    let alpha = closings.get("alpha:7000").copied();
    assert!(!banner_shown(near(80), alpha, after(1)));
    let beta = closings.get("beta:7000").copied();
    assert!(banner_shown(near(80), beta, after(1)));
    close(
        &mut closings,
        "beta:7000".into(),
        threshold(90),
        after(HIDDEN_FOR_MILLIS),
    );
    assert_eq!(closings.len(), 1, "the closing of alpha is over");
    assert!(closings.contains_key("beta:7000"));
}
