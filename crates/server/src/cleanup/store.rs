//! Cleanups on the storage, run on the database thread. The traits are
//! defined here, on the consumer side; what leaves is decided by
//! `plan::plan` alone.
//!
//! The messages are read once, in the transaction that removes them; only
//! the backup before emptying a channel reads them once more, before. A
//! retention works by pages of messages, one transaction each, so that a
//! long channel does not hold the database. Only what will be broadcast is
//! kept: one message per channel, a reset beyond, and the channels where
//! messages left, whose readers get their unread counts again (`apply`).

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use disvoice_protocol::{
    ChannelId, ChatMessage, CleanupCount, CleanupTarget, MessageId, Timestamp,
};

use super::plan::{self, Candidate, Page, Reach, Selection, backs_up, reach};
use crate::chat::{AttachmentWriter, ChannelLookup, ChatPlace, MessageReader, MessageWriter};
use crate::files::FileReader;
use crate::provisioning::{Atomic, BackupError, Snapshot, back_up};
use crate::rights::Denied;
use crate::storage::StoreError;

/// Reading of the messages a cleanup may remove.
pub(crate) trait CleanupReader {
    /// Messages within `reach` and `page`, in the order of their ids, with
    /// their files, pin and text.
    fn candidates(&self, reach: Reach, page: Page) -> Result<Vec<Candidate>, StoreError>;
}

/// Storage a cleanup runs on.
pub(crate) trait CleanupStore:
    CleanupReader
    + ChannelLookup
    + FileReader
    + AttachmentWriter
    + MessageWriter
    + MessageReader
    + Atomic
    + Snapshot
{
}

impl<S> CleanupStore for S where
    S: CleanupReader
        + ChannelLookup
        + FileReader
        + AttachmentWriter
        + MessageWriter
        + MessageReader
        + Atomic
        + Snapshot
{
}

/// Cleanup not done.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CleanError {
    /// The target names a channel or a file that does not exist.
    #[error("cleanup target not found")]
    NotFound,
    /// The admin who asked for it no longer is one.
    #[error(transparent)]
    Forbidden(#[from] Denied),
    /// The backup before emptying a channel failed: nothing is removed.
    #[error(transparent)]
    Backup(#[from] BackupError),
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Is `id` a channel of the layout? A conversation is not one: only its
/// participants reach it, an admin neither (F330).
fn is_channel<S: ChannelLookup>(store: &S, id: ChannelId) -> Result<bool, StoreError> {
    Ok(matches!(store.chat_place(id)?, Some(ChatPlace::Channel(_))))
}

/// Checks that the channel or the file of `target` exists, in a channel of
/// the layout: a conversation or one of its files is unknown here (F330).
pub(crate) fn check_target<S: ChannelLookup + FileReader>(
    store: &S,
    target: CleanupTarget,
) -> Result<(), CleanError> {
    let exists = match target {
        CleanupTarget::ChannelMessages { channel_id }
        | CleanupTarget::ChannelFiles { channel_id }
        | CleanupTarget::Retention { channel_id, .. } => is_channel(store, channel_id)?,
        CleanupTarget::File { file_id } => match store.stored_file(file_id)? {
            Some(stored) => is_channel(store, stored.channel)?,
            None => false,
        },
        CleanupTarget::FilesOlderThan { .. } | CleanupTarget::DirectMessagesOlderThan { .. } => {
            true
        }
    };
    exists.then_some(()).ok_or(CleanError::NotFound)
}

fn candidates<S: CleanupReader>(
    store: &S,
    target: CleanupTarget,
    now: Timestamp,
    page: Page,
) -> Result<Vec<Candidate>, StoreError> {
    match reach(target, now) {
        Reach::Nothing => Ok(Vec::new()),
        reach => store.candidates(reach, page),
    }
}

/// What `target` would remove at `now`, without touching anything.
pub(crate) fn preview<S: CleanupReader>(
    store: &S,
    target: CleanupTarget,
    now: Timestamp,
) -> Result<Selection, StoreError> {
    let candidates = candidates(store, target, now, Page::ALL)?;
    Ok(plan::plan(target, now, &candidates))
}

/// What the readers of a channel learn of a cleanup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Notice {
    /// One message stays, with its remaining files; `edited_at` does not
    /// change.
    Edited(Box<ChatMessage>),
    /// One message is deleted.
    Deleted(MessageId),
    /// Several messages changed, the newest being this one: the channel is
    /// to be reloaded.
    Reset(MessageId),
}

impl Notice {
    /// Newest message the notice is about.
    fn newest(&self) -> MessageId {
        match self {
            Notice::Edited(message) => message.id,
            Notice::Deleted(id) | Notice::Reset(id) => *id,
        }
    }
}

/// What a cleanup removed and what it tells the sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Removed {
    /// Messages, files and bytes removed.
    pub(crate) count: CleanupCount,
    /// What each channel touched learns.
    pub(crate) notices: BTreeMap<ChannelId, Notice>,
    /// Channels where messages were deleted: their unread counts change.
    pub(crate) emptied: BTreeSet<ChannelId>,
}

/// A cleanup to run: what, when, and by pages of how many messages
/// (`None`: all in one transaction).
#[derive(Debug, Clone)]
pub(crate) struct Job {
    /// Target.
    pub(crate) target: CleanupTarget,
    /// Instant the ages are measured from.
    pub(crate) now: Timestamp,
    /// Messages read per transaction.
    pub(crate) batch: Option<usize>,
}

/// Notes what the readers of `channel` learn of message `id`: that
/// message, or a reset up to the newest message touched.
fn note(
    notices: &mut BTreeMap<ChannelId, Notice>,
    (channel, id): (ChannelId, MessageId),
    notice: impl FnOnce() -> Result<Notice, StoreError>,
) -> Result<(), StoreError> {
    match notices.entry(channel) {
        Entry::Vacant(entry) => {
            entry.insert(notice()?);
        }
        Entry::Occupied(mut entry) => {
            let newest = entry.get().newest().max(id);
            entry.insert(Notice::Reset(newest));
        }
    }
    Ok(())
}

/// Removes `selection`, noting what the sessions learn.
fn remove<S: CleanupStore>(
    store: &mut S,
    selection: &Selection,
    done: &mut Batch,
) -> Result<(), StoreError> {
    for (channel, id, files) in &selection.stripped {
        store.detach(*id, files)?;
        let read = &*store;
        note(&mut done.notices, (*channel, *id), || {
            let message = read.message(*id)?;
            let message = message.ok_or_else(|| StoreError::Corrupt(format!("{id} vanished")))?;
            Ok(Notice::Edited(Box::new(message)))
        })?;
    }
    for (channel, id) in &selection.deleted {
        store.delete_message(*id)?;
        note(&mut done.notices, (*channel, *id), || {
            Ok(Notice::Deleted(*id))
        })?;
        done.emptied.insert(*channel);
    }
    Ok(())
}

/// What one transaction did.
#[derive(Debug, Default)]
pub(crate) struct Batch {
    count: CleanupCount,
    notices: BTreeMap<ChannelId, Notice>,
    emptied: BTreeSet<ChannelId>,
    /// Messages read, and the last of them.
    read: usize,
    last: Option<MessageId>,
}

/// One transaction: reads `page`, removes what `plan` selects among it.
pub(crate) fn step<S: CleanupStore>(
    store: &mut S,
    job: &Job,
    page: Page,
) -> Result<Batch, StoreError> {
    store.atomically(|store| {
        let candidates = candidates(store, job.target, job.now, page)?;
        let selection = plan::plan(job.target, job.now, &candidates);
        let mut done = Batch {
            count: selection.count,
            read: candidates.len(),
            last: candidates.last().map(|c| c.id),
            ..Batch::default()
        };
        remove(store, &selection, &mut done)?;
        Ok(done)
    })
}

/// Checks the target and backs up the database first if the target asks
/// for it and something leaves (F257).
pub(crate) fn begin<S: CleanupStore>(
    store: &mut S,
    job: &Job,
    backup_dir: &Path,
) -> Result<(), CleanError> {
    check_target(store, job.target)?;
    if backs_up(job.target) && !preview(store, job.target, job.now)?.deleted.is_empty() {
        back_up(store, backup_dir, job.now)?;
    }
    Ok(())
}

/// Where a cleanup stands between two transactions: what left so far, the
/// next page.
#[derive(Debug)]
pub(crate) struct Progress {
    removed: Removed,
    page: Page,
}

impl Progress {
    /// Nothing done yet.
    pub(crate) fn new(job: &Job) -> Self {
        Self {
            removed: Removed::default(),
            page: Page {
                after: None,
                size: job.batch,
            },
        }
    }

    /// Next page to read.
    pub(crate) fn page(&self) -> Page {
        self.page
    }

    /// Has a page been committed already?
    pub(crate) fn started(&self) -> bool {
        self.page.after.is_some()
    }

    /// Takes in what a transaction did; `true` if another page follows. A
    /// failure after a committed page stops there and keeps what left; a
    /// failure of the first page is returned.
    pub(crate) fn absorb(&mut self, done: Result<Batch, StoreError>) -> Result<bool, StoreError> {
        let done = match done {
            Ok(done) => done,
            Err(error) if self.started() => {
                tracing::warn!("cleanup stopped midway: {error}");
                return Ok(false);
            }
            Err(error) => return Err(error),
        };
        plan::add(&mut self.removed.count, done.count);
        for (channel, notice) in done.notices {
            note(
                &mut self.removed.notices,
                (channel, notice.newest()),
                || Ok(notice),
            )?;
        }
        self.removed.emptied.extend(done.emptied);
        // A full page: there may be more.
        let more = self.page.size == Some(done.read) && done.last.is_some();
        self.page.after = done.last;
        Ok(more)
    }

    /// What left.
    pub(crate) fn finish(self) -> Removed {
        self.removed
    }
}

/// Cleanup in one call: checks the target, backs up if needed, then
/// removes, page by page if `job.batch` says so. The retention and the
/// purge of the direct messages run their pages one call each instead
/// (`apply`).
pub(crate) fn clean<S: CleanupStore>(
    store: &mut S,
    job: &Job,
    backup_dir: &Path,
) -> Result<Removed, CleanError> {
    begin(store, job, backup_dir)?;
    let mut progress = Progress::new(job);
    while progress.absorb(step(store, job, progress.page()))? {}
    Ok(progress.finish())
}

#[cfg(test)]
mod tests;
