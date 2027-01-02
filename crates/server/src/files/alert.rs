//! Storage alert (F260, F267): computed again after each write or erasure
//! of a content, after a change of the limits (threshold included) and at
//! each retention pass; when it changes, the connected admins
//! receive `storage_alert`, and a line goes to the logs when the threshold
//! is crossed.
//!
//! No lock is held across an `.await`: the usage is read on the database
//! thread, which numbers the readings in order; the result is kept only if
//! no later reading was kept before it.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use disvoice_protocol::{Percent, ServerMessage, StorageAlert};
use tokio::sync::watch;

use super::blob::BlobStore;
use super::quota;
use super::store::UsageReader;
use crate::hub::Scope;
use crate::net::Context;
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// Alert of the server, and the number of the reading it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Reading {
    number: u64,
    alert: StorageAlert,
}

/// Current storage alert, read by each `welcome`.
#[derive(Debug)]
pub(crate) struct AlertState {
    current: watch::Sender<Reading>,
    readings: Arc<AtomicU64>,
}

impl Default for AlertState {
    fn default() -> Self {
        let first = Reading {
            number: 0,
            alert: StorageAlert::None,
        };
        Self {
            current: watch::Sender::new(first),
            readings: Arc::new(AtomicU64::new(0)),
        }
    }
}

impl AlertState {
    /// Keeps `reading` unless a later one was kept; returns the alert it
    /// replaced if the alert changed.
    fn keep(&self, reading: Reading) -> Option<StorageAlert> {
        let mut replaced = None;
        self.current.send_if_modified(|kept| {
            if reading.number <= kept.number {
                return false;
            }
            let previous = kept.alert;
            *kept = reading;
            replaced = (previous != reading.alert).then_some(previous);
            replaced.is_some()
        });
        replaced
    }
}

/// Computes the alert again and spreads it if it changed. A failure is
/// logged: the alert stays as it was.
pub(crate) async fn refresh_alert(context: &Context) {
    let readings = Arc::clone(&context.files.alert.readings);
    let read = context
        .database
        .call(move |store| {
            let limits = store.server_settings()?.limits;
            let used = store.stored_bytes()?;
            // Numbered on the database thread: in the order of the readings.
            let number = readings.fetch_add(1, Ordering::Relaxed) + 1;
            Ok::<_, StoreError>((number, used, limits))
        })
        .await;
    let (number, used, limits) = match read {
        Ok(Ok(read)) => read,
        Ok(Err(error)) | Err(error) => {
            tracing::warn!("storage alert not computed: {error}");
            return;
        }
    };
    let disk = context.files.blobs.space().await.ok();
    let alert = quota::alert(used, limits, disk);
    let Some(previous) = context.files.alert.keep(Reading { number, alert }) else {
        return;
    };
    if matches!(previous, StorageAlert::None) != matches!(alert, StorageAlert::None) {
        log(alert);
    }
    let message = ServerMessage::StorageAlert { alert };
    // Hub stopped: the server is stopping.
    let _ = context.hub.broadcast(Scope::Storage, message).await;
}

/// Current alert, before filtering by role.
pub(crate) fn current_alert(context: &Context) -> StorageAlert {
    context.files.alert.current.borrow().alert
}

fn log(alert: StorageAlert) {
    let percent = |share: Option<Percent>| {
        share.map_or_else(|| "-".to_owned(), |share| format!("{} %", share.get()))
    };
    match alert {
        StorageAlert::NearLimit(near) => tracing::warn!(
            "storage near its limit: quota {}, disk {}",
            percent(near.quota()),
            percent(near.disk())
        ),
        StorageAlert::None | StorageAlert::Unknown => tracing::info!("storage alert lifted"),
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{AlertPercent, NearLimit};

    use super::*;

    fn near() -> StorageAlert {
        let share = Percent::new(85).ok();
        StorageAlert::NearLimit(NearLimit::new(share, None, AlertPercent::DEFAULT).unwrap())
    }

    /// An older reading arriving late does not replace a newer one.
    #[test]
    fn a_late_reading_is_ignored() {
        let state = AlertState::default();
        let newer = Reading {
            number: 2,
            alert: near(),
        };
        assert_eq!(state.keep(newer), Some(StorageAlert::None));
        let older = Reading {
            number: 1,
            alert: StorageAlert::None,
        };
        assert_eq!(state.keep(older), None);
        assert_eq!(state.current.borrow().alert, near());
        let same = Reading {
            number: 3,
            alert: near(),
        };
        assert_eq!(state.keep(same), None, "unchanged: nothing to spread");
    }
}
