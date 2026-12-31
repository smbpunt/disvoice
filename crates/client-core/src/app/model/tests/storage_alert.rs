//! Storage alert banner closed by an admin (F267): hidden 7 days on this
//! client for this server only, back as soon as the threshold changes;
//! the closing is saved with the interface settings.

use std::sync::Arc;
use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{AlertPercent, NearLimit, Percent, ServerMessage, StorageAlert};

use super::Harness;
use super::storage::{A, TestClock, advance, storage};
use crate::app::command::Command;
use crate::app::intent::{Intent, StorageIntent};
use crate::app::storage_alert::HIDDEN_FOR_MILLIS;
use crate::servers::ServerId;

const SEVEN_DAYS: Duration = Duration::from_millis(HIDDEN_FOR_MILLIS as u64);
const MILLI: Duration = Duration::from_millis(1);

fn near_limit(threshold: u64) -> ServerMessage {
    ServerMessage::StorageAlert {
        alert: StorageAlert::NearLimit(
            NearLimit::new(
                Some(Percent::new(95).unwrap()),
                None,
                AlertPercent::new(threshold).unwrap(),
            )
            .unwrap(),
        ),
    }
}

/// Admin of "Alpha" near its limit under 80 %, the clock stopped.
fn alerted() -> Harness {
    let mut harness = Harness::new();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    harness.connect(1, "Alpha", Role::Admin);
    harness.message(A, near_limit(80));
    harness
}

fn shown(harness: &Harness) -> bool {
    harness.server_view().storage_alert.is_some()
}

/// Closes the banner; the interface settings saved with it.
fn close(harness: &mut Harness) {
    let alert = harness.server_view().storage_alert.expect("banner");
    let commands = harness.intent(alert.close);
    assert!(
        matches!(commands.as_slice(), [Command::SaveInterface(prefs)] if prefs.storage_alerts.len() == 1),
        "{commands:?}"
    );
}

#[test]
fn a_closed_banner_comes_back_after_seven_days() {
    let mut harness = alerted();
    close(&mut harness);
    assert!(!shown(&harness));
    advance(&mut harness, SEVEN_DAYS - MILLI);
    assert!(!shown(&harness), "just before 7 days");
    advance(&mut harness, MILLI);
    assert!(shown(&harness), "at 7 days");
}

#[test]
fn a_closed_banner_comes_back_when_the_threshold_changes() {
    let mut harness = alerted();
    close(&mut harness);
    harness.message(A, near_limit(80));
    assert!(!shown(&harness), "same threshold");
    harness.message(A, near_limit(90));
    assert!(shown(&harness), "new threshold");
}

/// Simplest rule: an alert that goes away then comes back within the
/// 7 days, under the same threshold, stays closed.
#[test]
fn a_returning_alert_stays_closed() {
    let mut harness = alerted();
    close(&mut harness);
    harness.message(
        A,
        ServerMessage::StorageAlert {
            alert: StorageAlert::None,
        },
    );
    advance(&mut harness, Duration::from_secs(3600));
    harness.message(A, near_limit(80));
    assert!(!shown(&harness));
}

#[test]
fn closing_one_server_leaves_the_others() {
    let mut harness = alerted();
    harness.connect(2, "Beta", Role::Admin);
    harness.message(ServerId(2), near_limit(80));
    close(&mut harness);
    harness.intent(Intent::SelectServer(ServerId(2)));
    assert!(shown(&harness), "Beta keeps its banner");
    harness.intent(Intent::SelectServer(A));
    assert!(!shown(&harness));
}

/// Nothing is closed without a banner: no alert, or a member.
#[test]
fn only_a_shown_banner_closes() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Admin);
    assert!(
        harness
            .intent(storage(StorageIntent::CloseAlert))
            .is_empty()
    );
    let mut member = Harness::new();
    member.connect(1, "Alpha", Role::Member);
    member.message(A, near_limit(80));
    assert!(member.intent(storage(StorageIntent::CloseAlert)).is_empty());
}

/// The closing read back at the next launch keeps the banner hidden.
#[test]
fn a_closing_survives_a_restart() {
    let mut harness = alerted();
    close(&mut harness);
    let prefs = harness.model.interface.clone();
    let mut restarted = alerted();
    restarted.model.interface = prefs;
    assert!(!shown(&restarted));
}
