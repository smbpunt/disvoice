//! Uploads that new rights cut (F607): those not received whole yet, towards a
//! channel where their sender may no longer send a file, whatever the cause, and
//! those whose channel is gone. On the database thread, right after the table is
//! published, before whoever changed the rights is answered: nothing more is
//! received after it. One received whole waits as before: `send_message` reads
//! the right again (F236).
//! What they leave on the disk is erased apart, by [`erase_freed`].

use std::sync::{Arc, Weak};

use tokio::sync::mpsc;

use super::lifecycle::collect;
use super::store::{Destination, PendingUpload, UploadFilter, UploadReader, UploadWriter};
use super::transfers::Transfers;
use crate::net::Context;
use crate::rights::RightsTable;
use crate::storage::StoreError;

/// Some uploads were cut: what they held is to be erased.
pub(crate) struct Freed;

/// Cuts the uploads that the rights no longer allow.
pub(crate) struct UploadCuts {
    transfers: Transfers,
    freed: mpsc::UnboundedSender<Freed>,
}

impl UploadCuts {
    /// Cuts the receptions of `transfers`; what is freed is told to the second
    /// half.
    pub(crate) fn new(transfers: Transfers) -> (Self, mpsc::UnboundedReceiver<Freed>) {
        let (freed, told) = mpsc::unbounded_channel();
        (Self { transfers, freed }, told)
    }

    /// Removes the uploads that `table` no longer allows, then cuts every
    /// reception whose upload is not pending any more.
    pub(crate) fn apply<S: UploadReader + UploadWriter>(
        &self,
        store: &mut S,
        table: &RightsTable,
    ) -> Result<(), StoreError> {
        let (kept, cut): (Vec<PendingUpload>, Vec<PendingUpload>) = store
            .uploads()?
            .into_iter()
            .partition(|upload| upload.is_complete() || still_allowed(upload, table));
        for upload in &cut {
            store.remove_uploads(UploadFilter::One(upload.id))?;
        }
        let kept: Vec<_> = kept.iter().map(|upload| upload.id).collect();
        self.transfers.keep(&kept);
        if !cut.is_empty() {
            // Nobody left to erase: the server stops, the next start does it.
            let _ = self.freed.send(Freed);
        }
        Ok(())
    }
}

/// Does `table` still allow what this upload is for? The rights of a channel
/// say nothing of the other destinations.
fn still_allowed(upload: &PendingUpload, table: &RightsTable) -> bool {
    match upload.destination {
        Destination::Channel(channel) => table.still_sends_files(upload.owner.user, channel),
        Destination::GifLibrary
        | Destination::Avatar
        | Destination::ServerPhoto
        | Destination::ThemeBackground => true,
    }
}

/// Erases what the cut uploads leave on the disk, each time some are. `context`
/// is only borrowed, so that this task keeps nothing alive.
pub(crate) fn erase_freed(context: &Arc<Context>, mut freed: mpsc::UnboundedReceiver<Freed>) {
    let context: Weak<Context> = Arc::downgrade(context);
    tokio::spawn(async move {
        while let Some(Freed) = freed.recv().await {
            let Some(context) = context.upgrade() else {
                break;
            };
            collect(&context).await;
        }
    });
}

#[cfg(test)]
mod tests;
