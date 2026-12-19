//! Cleanups on the storage, run on the database thread. The traits are
//! defined here, on the consumer side; what leaves is decided by
//! `plan::plan` alone.
//!
//! The messages are read once, in the transaction that removes them; only
//! the backup before emptying a channel reads them once more, before. A
//! retention works by pages of messages, one transaction each, so that a
//! long channel does not hold the database. Only what will be broadcast is
//! kept: one message per channel, a reset beyond.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::path::Path;

use disvoice_protocol::{
    ChannelId, ChatMessage, CleanupCount, CleanupTarget, MessageId, Timestamp, UnreadCount, UserId,
};

use super::plan::{self, Candidate, Page, Reach, Selection, backs_up, reach};
use crate::chat::{
    AttachmentWriter, ChannelLookup, ChatPlace, MessageReader, MessageWriter, ReadStateStore,
};
use crate::files::FileReader;
use crate::provisioning::{Atomic, BackupError, Snapshot, back_up};
use crate::rights::HistoryFloor;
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
    + ReadStateStore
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
        + ReadStateStore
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

/// An online user whose unread counts may change, and the channels whose
/// chat they read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Watcher {
    /// User.
    pub(crate) user: UserId,
    /// Their history floor.
    pub(crate) floor: HistoryFloor,
    /// Channels whose chat they read.
    pub(crate) channels: Vec<ChannelId>,
}

/// What the readers of a channel learn of a cleanup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Notice {
    /// One message stays, with its remaining files; `edited_at` does not
    /// change.
    Edited(Box<ChatMessage>),
    /// One message is deleted.
    Deleted(MessageId),
    /// Several messages changed: the channel is to be reloaded.
    Reset,
}

/// What a cleanup removed and what it tells the sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Removed {
    /// Messages, files and bytes removed.
    pub(crate) count: CleanupCount,
    /// What each channel touched learns.
    pub(crate) notices: BTreeMap<ChannelId, Notice>,
    /// Users whose unread counts changed.
    pub(crate) refreshed: Vec<UserId>,
}

/// A cleanup to run: what, when, for whom, and by pages of how many
/// messages (`None`: all in one transaction).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Job<'a> {
    /// Target.
    pub(crate) target: CleanupTarget,
    /// Instant the ages are measured from.
    pub(crate) now: Timestamp,
    /// Online users whose unread counts may change.
    pub(crate) watchers: &'a [Watcher],
    /// Messages read per transaction.
    pub(crate) batch: Option<usize>,
}

/// Notes what the readers of `channel` learn: one message, or a reset.
fn note(
    notices: &mut BTreeMap<ChannelId, Notice>,
    channel: ChannelId,
    notice: impl FnOnce() -> Result<Notice, StoreError>,
) -> Result<(), StoreError> {
    match notices.entry(channel) {
        Entry::Vacant(entry) => {
            entry.insert(notice()?);
        }
        Entry::Occupied(mut entry) => {
            entry.insert(Notice::Reset);
        }
    }
    Ok(())
}

/// Unread counts of the watchers, on the channels they read.
fn unread<S: ReadStateStore>(
    store: &S,
    watchers: &[Watcher],
) -> Result<Vec<Vec<UnreadCount>>, StoreError> {
    let read = |watcher: &Watcher| {
        let counts = store.unread_counts(watcher.user, watcher.floor)?;
        let readable = |count: &UnreadCount| watcher.channels.contains(&count.channel_id);
        Ok(counts.into_iter().filter(readable).collect())
    };
    watchers.iter().map(read).collect()
}

/// Removes `selection`, noting what the sessions learn.
fn remove<S: CleanupStore>(
    store: &mut S,
    selection: &Selection,
    notices: &mut BTreeMap<ChannelId, Notice>,
) -> Result<(), StoreError> {
    for (channel, id, files) in &selection.stripped {
        store.detach(*id, files)?;
        let read = &*store;
        note(notices, *channel, || {
            let message = read.message(*id)?;
            let message = message.ok_or_else(|| StoreError::Corrupt(format!("{id} vanished")))?;
            Ok(Notice::Edited(Box::new(message)))
        })?;
    }
    for (channel, id) in &selection.deleted {
        store.delete_message(*id)?;
        note(notices, *channel, || Ok(Notice::Deleted(*id)))?;
    }
    Ok(())
}

/// What one transaction did.
#[derive(Debug, Default)]
struct Batch {
    count: CleanupCount,
    notices: BTreeMap<ChannelId, Notice>,
    /// Unread counts before its first deletion, if it deleted.
    before: Option<Vec<Vec<UnreadCount>>>,
    /// Messages read, and the last of them.
    read: usize,
    last: Option<MessageId>,
}

/// One transaction: reads `page`, removes what `plan` selects among it.
fn batch<S: CleanupStore>(store: &mut S, job: &Job<'_>, page: Page) -> Result<Batch, StoreError> {
    store.atomically(|store| {
        let candidates = candidates(store, job.target, job.now, page)?;
        let selection = plan::plan(job.target, job.now, &candidates);
        let mut done = Batch {
            count: selection.count,
            read: candidates.len(),
            last: candidates.last().map(|c| c.id),
            ..Batch::default()
        };
        if !selection.deleted.is_empty() {
            done.before = Some(unread(store, job.watchers)?);
        }
        remove(store, &selection, &mut done.notices)?;
        Ok(done)
    })
}

/// Cleanup asked by an admin or run by the retention: checks the target,
/// backs up the database first if the target asks for it and something
/// leaves (F257), then removes, page by page if `job.batch` says so. A
/// failure after a committed page stops there: what left is returned.
pub(crate) fn clean<S: CleanupStore>(
    store: &mut S,
    job: &Job<'_>,
    backup_dir: &Path,
) -> Result<Removed, CleanError> {
    check_target(store, job.target)?;
    if backs_up(job.target) && !preview(store, job.target, job.now)?.deleted.is_empty() {
        back_up(store, backup_dir, job.now)?;
    }
    let mut removed = Removed::default();
    let mut before = None;
    let mut page = Page {
        after: None,
        size: job.batch,
    };
    loop {
        let done = match batch(store, job, page) {
            Ok(done) => done,
            Err(error) if page.after.is_some() => {
                tracing::warn!("cleanup {:?} stopped midway: {error}", job.target);
                break;
            }
            Err(error) => return Err(error.into()),
        };
        plan::add(&mut removed.count, done.count);
        for (channel, notice) in done.notices {
            note(&mut removed.notices, channel, || Ok(notice))?;
        }
        before = before.or(done.before);
        // A full page: there may be more.
        if job.batch != Some(done.read) || done.last.is_none() {
            break;
        }
        page.after = done.last;
    }
    if let Some(before) = before {
        removed.refreshed = changed(store, job.watchers, &before);
    }
    Ok(removed)
}

/// Users whose unread counts differ from `before`; after the commit, a
/// failure to read them is logged and nobody is refreshed.
fn changed<S: ReadStateStore>(
    store: &S,
    watchers: &[Watcher],
    before: &[Vec<UnreadCount>],
) -> Vec<UserId> {
    match unread(store, watchers) {
        Ok(after) => watchers
            .iter()
            .zip(before.iter().zip(&after))
            .filter(|(_, (before, after))| before != after)
            .map(|(watcher, _)| watcher.user)
            .collect(),
        Err(error) => {
            tracing::warn!("unread counts not read after a cleanup: {error}");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests;
