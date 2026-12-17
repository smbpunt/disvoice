//! F276: the view tells the interface when Tab or Shift+Tab brought the
//! focus to a field from another one; it then selects the field's value.

use super::Harness;
use crate::app::focus::FocusArrival;
use crate::app::intent::{Field, Intent, SettingsTab};

fn arrival(harness: &Harness) -> (Option<Field>, FocusArrival) {
    let view = harness.view();
    (view.focus, view.focus_arrival)
}

/// Opening places the focus; Tab and Shift+Tab from another field arrive
/// by Tab, whatever the value (the field checks it is not empty).
#[test]
fn tab_and_shift_tab_arrive_by_tab() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenAddServer);
    harness.intent(Intent::Edit(Field::Port, "7443".into()));
    assert_eq!(arrival(&harness), (Some(Field::Host), FocusArrival::Placed));
    harness.intent(Intent::FocusNext(Field::Host));
    assert_eq!(arrival(&harness), (Some(Field::Port), FocusArrival::Tab));
    harness.intent(Intent::FocusPrevious(Field::Port));
    assert_eq!(arrival(&harness), (Some(Field::Host), FocusArrival::Tab));
    // Reopened: placed again.
    harness.intent(Intent::Cancel);
    harness.intent(Intent::OpenAddServer);
    assert_eq!(arrival(&harness), (Some(Field::Host), FocusArrival::Placed));
}

/// Tab that does not change field: the only field of a form, a field
/// foreign to the form, no form at all; nothing is selected.
#[test]
fn tab_that_stays_in_place_selects_nothing() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Identity));
    harness.intent(Intent::Edit(Field::IdentityPath, "/tmp/id.json".into()));
    harness.intent(Intent::FocusNext(Field::IdentityPath));
    assert_eq!(
        arrival(&harness),
        (Some(Field::IdentityPath), FocusArrival::Placed)
    );
    harness.intent(Intent::FocusPrevious(Field::IdentityPath));
    assert_eq!(arrival(&harness).1, FocusArrival::Placed);
    harness.intent(Intent::Cancel);
    harness.intent(Intent::FocusNext(Field::Composer));
    assert_eq!(arrival(&harness).1, FocusArrival::Placed);
}
