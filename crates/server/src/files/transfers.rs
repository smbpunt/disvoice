//! Parts being received, so that `cancel_upload` or the end of an upload
//! cuts its `PUT` at once, without waiting for the TCP connection (T76).
//! The lock is held only for a map operation, never across an `await`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use disvoice_protocol::UploadId;
use tokio::sync::watch;

use super::store::Part;

/// Parts being received, each with its number: a guard only removes its
/// own entry.
#[derive(Debug, Default)]
struct Active {
    next: u64,
    parts: HashMap<(UploadId, Part), (u64, watch::Sender<()>)>,
}

/// Parts being received.
#[derive(Debug, Clone, Default)]
pub(crate) struct Transfers {
    active: Arc<Mutex<Active>>,
}

impl Transfers {
    fn lock(&self) -> std::sync::MutexGuard<'_, Active> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Registers the reception of a part; `None` if it is already being
    /// received.
    pub(crate) fn start(&self, id: UploadId, part: Part) -> Option<Transfer> {
        let mut active = self.lock();
        if active.parts.contains_key(&(id, part)) {
            return None;
        }
        active.next += 1;
        let number = active.next;
        let (sender, cancelled) = watch::channel(());
        active.parts.insert((id, part), (number, sender));
        Some(Transfer {
            transfers: self.clone(),
            key: (id, part),
            number,
            cancelled,
        })
    }

    /// Cuts the receptions of these uploads.
    pub(crate) fn cancel(&self, ids: &[UploadId]) {
        // Dropping a sender wakes its transfer.
        self.lock().parts.retain(|(id, _), _| !ids.contains(id));
    }

    /// Cuts the receptions of every upload but these, the ones still pending.
    pub(super) fn keep(&self, pending: &[UploadId]) {
        self.lock().parts.retain(|(id, _), _| pending.contains(id));
    }
}

/// Reception of a part, registered until dropped.
#[derive(Debug)]
pub(crate) struct Transfer {
    transfers: Transfers,
    key: (UploadId, Part),
    number: u64,
    cancelled: watch::Receiver<()>,
}

impl Transfer {
    /// Resolves when the upload is cancelled.
    pub(crate) async fn cancelled(&mut self) {
        // `Err`: the sender is gone, which is the signal.
        while self.cancelled.changed().await.is_ok() {}
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        let mut active = self.transfers.lock();
        let own = active.parts.get(&self.key);
        if own.is_some_and(|(number, _)| *number == self.number) {
            active.parts.remove(&self.key);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn upload(id: u64) -> UploadId {
        UploadId::new(id).unwrap()
    }

    #[tokio::test]
    async fn a_part_is_received_once_at_a_time() {
        let transfers = Transfers::default();
        let first = transfers.start(upload(1), Part::File).unwrap();
        assert!(transfers.start(upload(1), Part::File).is_none());
        assert!(transfers.start(upload(1), Part::Thumbnail).is_some());
        drop(first);
        assert!(transfers.start(upload(1), Part::File).is_some());
    }

    #[tokio::test]
    async fn cancelling_wakes_the_transfer() {
        let transfers = Transfers::default();
        let mut file = transfers.start(upload(1), Part::File).unwrap();
        let mut other = transfers.start(upload(2), Part::File).unwrap();
        transfers.cancel(&[upload(1)]);
        tokio::time::timeout(Duration::from_secs(1), file.cancelled())
            .await
            .expect("cancelled");
        let still = tokio::time::timeout(Duration::from_millis(20), other.cancelled()).await;
        assert!(still.is_err(), "another upload goes on");
        transfers.keep(&[upload(2)]);
        let still = tokio::time::timeout(Duration::from_millis(20), other.cancelled()).await;
        assert!(still.is_err(), "still pending");
        transfers.keep(&[upload(1)]);
        tokio::time::timeout(Duration::from_secs(1), other.cancelled())
            .await
            .expect("no longer pending");
        // A cancelled part can be sent again.
        drop(file);
        assert!(transfers.start(upload(1), Part::File).is_some());
    }
}
