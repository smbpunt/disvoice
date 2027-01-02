//! Storage alert banner closed by an admin (F267): closed, it stays hidden
//! 7 days on this client, for this server only, unless the threshold in
//! force changes. Pure rule; the closings are kept in `interface.json`
//! from one launch to the next, by server address.

use std::collections::BTreeMap;

use disvoice_protocol::{AlertPercent, StorageAlert, Timestamp};
use serde::{Deserialize, Serialize};

/// Time a closed banner stays hidden: 7 days, in milliseconds.
pub(crate) const HIDDEN_FOR_MILLIS: i64 = 7 * 24 * 60 * 60 * 1000;

/// Banner closed at `at`, while the alert threshold in force was
/// `threshold`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AlertClosed {
    pub(crate) at: Timestamp,
    pub(crate) threshold: AlertPercent,
}

impl AlertClosed {
    /// Is the closing still in force at `now`? From the closing to 7 days
    /// later, excluded; a date before the closing (clock set back) does
    /// not hide the banner.
    fn hides_at(self, now: Timestamp) -> bool {
        (self.at.0..self.at.0.saturating_add(HIDDEN_FOR_MILLIS)).contains(&now.0)
    }
}

/// Is the banner shown for this alert, given its last closing on this
/// server? Only for an alert near its limit; hidden while its closing is
/// in force and the threshold is the one it was closed under. An alert
/// that went away then came back within the 7 days stays hidden.
pub(crate) fn banner_shown(
    alert: StorageAlert,
    closed: Option<AlertClosed>,
    now: Timestamp,
) -> bool {
    match alert {
        StorageAlert::None | StorageAlert::Unknown => false,
        StorageAlert::NearLimit(near) => !closed
            .is_some_and(|closed| closed.threshold == near.threshold() && closed.hides_at(now)),
    }
}

/// Closings kept, by server address.
pub(crate) type AlertClosings = BTreeMap<String, AlertClosed>;

/// Records the closing of the banner of `server`; closings no longer in
/// force are forgotten on the way, so the file does not grow.
pub(crate) fn close(
    closings: &mut AlertClosings,
    server: String,
    threshold: AlertPercent,
    now: Timestamp,
) {
    closings.retain(|_, closed| closed.hides_at(now));
    closings.insert(server, AlertClosed { at: now, threshold });
}

#[cfg(test)]
mod tests;
