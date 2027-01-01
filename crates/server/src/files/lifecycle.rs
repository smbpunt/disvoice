//! Life of the contents on the disk: a received part is put in its place
//! then recorded; a content that nothing references any more leaves the
//! database first, the disk right after (F233, F238, F33, F83). Both go
//! through one gate, so that a content being erased is never the one a
//! reception has just put in place. The contents are reached through the
//! `BlobStore` trait only.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{ErrorCode, UploadId};
use tokio::sync::Mutex;

use super::alert;
use super::blob::{BlobHash, BlobStore, BlobWriter};
use super::disk::DiskBlobs;
use super::signature::Signature;
use super::store::{self as files_store, BlobIndex, Part, UploadFilter, UploadWriter};
use super::transfers::Transfers;
use crate::net::{Context, internal};
use crate::rights::SessionKey;
use crate::storage::{Database, SqliteStore, StoreError};

/// Files of the server: the contents on the disk and the parts being
/// received.
#[derive(Debug)]
pub(crate) struct Files {
    /// Contents on the disk.
    pub(crate) blobs: DiskBlobs,
    /// Parts being received.
    pub(crate) transfers: Transfers,
    /// Delay without progress after which a transfer is cut (30 s).
    pub(crate) idle_timeout: Duration,
    /// Held while a content is put in place or erased.
    gate: Arc<Mutex<()>>,
    /// Last storage alert computed (F260).
    pub(super) alert: alert::AlertState,
}

impl Files {
    /// Files stored in `blobs`; a transfer without progress for
    /// `idle_timeout` is cut.
    pub(crate) fn new(blobs: DiskBlobs, idle_timeout: Duration) -> Self {
        Self {
            blobs,
            transfers: Transfers::default(),
            idle_timeout,
            gate: Arc::new(Mutex::new(())),
            alert: alert::AlertState::default(),
        }
    }
}

/// Erases these contents from `blobs`; a failure is logged, the content
/// then waits for the next start. Returns the number erased.
async fn erase<B: BlobStore>(blobs: &B, hashes: &[BlobHash]) -> usize {
    let mut erased = 0;
    for hash in hashes {
        match blobs.remove(hash).await {
            Ok(()) => erased += 1,
            Err(error) => tracing::error!("content {} not erased: {error}", hash.as_str()),
        }
    }
    erased
}

/// Takes the unreferenced contents out of the database, then off the disk.
/// The gate must be held.
async fn sweep<B: BlobStore>(database: &Database, blobs: &B) -> Result<(), StoreError> {
    let hashes = database.call(|store| store.take_unreferenced()).await??;
    erase(blobs, &hashes).await;
    Ok(())
}

/// Erases what nothing references any more: to be called only after a
/// change that removed a reference to a content (file of a message,
/// message with files, channel, upload). The storage alert follows.
pub(crate) async fn collect(context: &Context) {
    {
        let _gate = context.files.gate.lock().await;
        // The change that freed the contents is already committed: a failure
        // leaves them for the next collection or the next start.
        if let Err(error) = sweep(&context.database, &context.files.blobs).await {
            tracing::warn!("unreferenced files left on disk: {error}");
        }
    }
    alert::refresh_alert(context).await;
}

/// A received part to put in place: which part, its content, its hash, its
/// size and its signature.
pub(crate) struct Received<W> {
    /// Upload and part.
    pub(crate) part: (UploadId, Part),
    /// Content written in its temporary place.
    pub(crate) writer: W,
    /// SHA-256 of the content.
    pub(crate) hash: BlobHash,
    /// Size of the content.
    pub(crate) size: u64,
    /// What its first bytes say of it (F249).
    pub(crate) signature: Signature,
}

/// Why a received content could not be settled.
#[derive(Debug, thiserror::Error)]
pub(crate) enum SettleError {
    /// The content could not be put in place.
    #[error("disk: {0}")]
    Disk(#[from] std::io::Error),
    /// The database failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The task stopped before the end (server stopping).
    #[error("settling task stopped")]
    Stopped,
}

/// Puts contents in place, runs `record` on the database, then erases what
/// nothing references (a content `record` did not keep), all under the
/// gate.
async fn put_in_place<B, R, F>(
    (database, blobs): (&Database, &B),
    gate: &Mutex<()>,
    contents: Vec<(B::Writer, BlobHash)>,
    record: F,
) -> Result<R, SettleError>
where
    B: BlobStore,
    R: Send + 'static,
    F: FnOnce(&mut SqliteStore) -> Result<R, StoreError> + Send + 'static,
{
    let _gate = gate.lock().await;
    for (writer, hash) in contents {
        writer.commit(&hash).await?;
    }
    let recorded = database.call(record).await??;
    sweep(database, blobs).await?;
    Ok(recorded)
}

/// Puts a received content in place, records it, then erases it again if
/// nothing references it, all under the gate. `false` if the upload is gone
/// meanwhile.
async fn settle<B: BlobStore>(
    database: &Database,
    blobs: &B,
    gate: &Mutex<()>,
    received: Received<B::Writer>,
) -> Result<bool, SettleError> {
    let Received {
        part: (id, part),
        writer,
        hash,
        size,
        signature,
    } = received;
    let contents = vec![(writer, hash.clone())];
    put_in_place((database, blobs), gate, contents, move |store| {
        store.record_part(id, part, (&hash, size), signature)
    })
    .await
}

/// Contents written outside an upload (a GIF of the drop folder, F274): put
/// in place, recorded by `record`, then erased if nothing references them,
/// under the gate shared with the uploads. The storage alert follows.
pub(crate) async fn place<R, F>(
    context: &Context,
    contents: Vec<(<DiskBlobs as BlobStore>::Writer, BlobHash)>,
    record: F,
) -> Result<R, SettleError>
where
    R: Send + 'static,
    F: FnOnce(&mut SqliteStore) -> Result<R, StoreError> + Send + 'static,
{
    let (database, blobs) = (&context.database, &context.files.blobs);
    let recorded = put_in_place((database, blobs), &context.files.gate, contents, record).await;
    alert::refresh_alert(context).await;
    recorded
}

/// Runs `settle` in a task of its own, which goes to the end even if the
/// request that asked for it is dropped (client gone, connection cut): a
/// content put in place is always recorded or erased again.
async fn settle_detached<B: BlobStore + Clone>(
    database: Database,
    blobs: B,
    gate: Arc<Mutex<()>>,
    received: Received<B::Writer>,
) -> Result<bool, SettleError> {
    let task = tokio::spawn(async move { settle(&database, &blobs, &gate, received).await });
    task.await.map_err(|_| SettleError::Stopped)?
}

/// A part was received whole: puts it in place and records it (F233). `false`
/// if its upload was cut meanwhile: nothing of it is kept.
pub(crate) async fn complete_part(
    context: &Context,
    received: Received<<DiskBlobs as BlobStore>::Writer>,
) -> Result<bool, ErrorCode> {
    let (database, blobs) = (context.database.clone(), context.files.blobs.clone());
    let gate = Arc::clone(&context.files.gate);
    let recorded = settle_detached(database, blobs, gate, received)
        .await
        .map_err(internal)?;
    alert::refresh_alert(context).await;
    Ok(recorded)
}

/// Removes these uploads from the registry of transfers and erases what
/// they leave unreferenced.
pub(crate) async fn forget_uploads(context: &Context, removed: &[UploadId]) {
    if removed.is_empty() {
        return;
    }
    context.files.transfers.cancel(removed);
    collect(context).await;
}

/// Removes the uploads selected by `which`, cuts their receptions and erases
/// what they leave unreferenced.
async fn drop_uploads(context: &Context, which: UploadFilter) -> Result<(), ErrorCode> {
    let call = context
        .database
        .call(move |store| store.remove_uploads(which));
    let removed = match call.await {
        // The database is closed, the server stops: the next start erases
        // all the uploads (`start`).
        Err(StoreError::Unavailable) => return Ok(()),
        result => result.map_err(internal)?.map_err(internal)?,
    };
    forget_uploads(context, &removed).await;
    Ok(())
}

/// Erases the uploads whose 10 minutes are over (F233).
pub(crate) async fn expire(context: &Context) -> Result<(), ErrorCode> {
    drop_uploads(context, UploadFilter::ExpiredAt(context.clock.now())).await
}

/// Erases the uploads of a closed session (F233).
pub(crate) async fn end_session(context: &Context, session: SessionKey) -> Result<(), ErrorCode> {
    drop_uploads(context, UploadFilter::Session(session)).await
}

/// `cancel_upload`: removes upload `id` if `session` may use it; nothing
/// for an unknown upload or another's.
pub(crate) async fn cancel(
    context: &Context,
    session: SessionKey,
    id: UploadId,
) -> Result<(), ErrorCode> {
    let removed = context
        .database
        .call(move |store| files_store::cancel(store, session, id))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    forget_uploads(context, &removed).await;
    Ok(())
}

/// Contents on the disk unknown to the database (to erase), and contents of
/// the database absent from the disk (an error, logged).
fn reconcile(on_disk: Vec<BlobHash>, known: Vec<BlobHash>) -> (Vec<BlobHash>, Vec<BlobHash>) {
    let on_disk: BTreeSet<BlobHash> = on_disk.into_iter().collect();
    let known: BTreeSet<BlobHash> = known.into_iter().collect();
    let orphans = on_disk.difference(&known).cloned().collect();
    let missing = known.difference(&on_disk).cloned().collect();
    (orphans, missing)
}

/// At startup: no upload survives a stop, what they held is erased, then
/// the disk and the database are compared.
pub(crate) async fn start<B: BlobStore>(database: &Database, blobs: &B) -> Result<(), StoreError> {
    database
        .call(|store| store.remove_uploads(UploadFilter::All))
        .await??;
    sweep(database, blobs).await?;
    let on_disk = match blobs.stored().await {
        Ok(on_disk) => on_disk,
        Err(error) => {
            tracing::error!("files folder unreadable: {error}");
            return Ok(());
        }
    };
    let known = database.call(|store| store.blob_hashes()).await??;
    let (orphans, missing) = reconcile(on_disk, known);
    let erased = erase(blobs, &orphans).await;
    if erased > 0 {
        tracing::warn!("{erased} orphan files erased from the disk");
    }
    for hash in missing {
        tracing::error!("file {} missing from the disk", hash.as_str());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
