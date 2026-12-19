//! What a cleanup or the retention removes (F247, F256, F258), in pure
//! logic: the only place that says which messages and which files leave.
//! `plan_cleanup`, `apply_cleanup`, the retention pass and the plan of the
//! configuration all go through [`plan`].
//!
//! The age of a file is that of its message; a message is older than N days
//! when more than N days passed since it was sent. A pinned message and its
//! files are spared by the retention, not by the cleanups of an admin. A
//! message without text that loses its last file leaves with it.

use disvoice_protocol::{
    ChannelId, CleanupCount, CleanupTarget, Days, FileId, MessageId, Retention, Timestamp,
};

/// Milliseconds in a day.
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// A message as the cleanup sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    /// Message.
    pub(crate) id: MessageId,
    /// Its channel.
    pub(crate) channel: ChannelId,
    /// Date it was sent.
    pub(crate) created_at: Timestamp,
    /// Pinned (F217).
    pub(crate) pinned: bool,
    /// It has a text: it stays when it loses all its files.
    pub(crate) has_text: bool,
    /// Its files and their size, in bytes.
    pub(crate) files: Vec<(FileId, u64)>,
}

/// Messages to read before planning: a superset of what may leave, derived
/// from the target by [`reach`]. [`plan`] decides alone among them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    /// Nothing can leave.
    Nothing,
    /// The messages of a channel, sent before this instant if given.
    Channel(ChannelId, Option<Timestamp>),
    /// The messages carrying files, sent before this instant, on the whole
    /// server.
    FilesBefore(Timestamp),
    /// The message of this file.
    File(FileId),
}

/// Window over the messages of a reach, in the order of their ids: a
/// retention reads and removes a long channel in several transactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Page {
    /// Only the messages after this one.
    pub(crate) after: Option<MessageId>,
    /// At most this many messages; `None`: all of them.
    pub(crate) size: Option<usize>,
}

impl Page {
    /// Every message of the reach.
    pub(crate) const ALL: Self = Self {
        after: None,
        size: None,
    };
}

/// What leaves.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Selection {
    /// Messages deleted, with their files.
    pub(crate) deleted: Vec<(ChannelId, MessageId)>,
    /// Messages that stay, without these files.
    pub(crate) stripped: Vec<(ChannelId, MessageId, Vec<FileId>)>,
    /// Messages, files and bytes removed.
    pub(crate) count: CleanupCount,
}

/// Adds `count` to `total`.
pub(crate) fn add(total: &mut CleanupCount, count: CleanupCount) {
    total.messages = total.messages.saturating_add(count.messages);
    total.files = total.files.saturating_add(count.files);
    total.bytes = total.bytes.saturating_add(count.bytes);
}

/// Days kept by a retention; `None`: forever.
pub(crate) fn retention_days(retention: Retention) -> Option<i64> {
    match retention {
        Retention::Forever => None,
        Retention::Days7 => Some(7),
        Retention::Days30 => Some(30),
        Retention::Days90 => Some(90),
        Retention::Days365 => Some(365),
    }
}

/// Instant before which a message is older than `days` days at `now`.
fn cutoff(now: Timestamp, days: i64) -> Timestamp {
    Timestamp(now.0.saturating_sub(days.saturating_mul(DAY_MS)))
}

fn cleanup_days(days: Days) -> i64 {
    i64::try_from(days.get()).unwrap_or(i64::MAX)
}

/// Instant before which a retention removes; `None`: forever.
fn retention_cutoff(now: Timestamp, retention: Retention) -> Option<Timestamp> {
    retention_days(retention).map(|days| cutoff(now, days))
}

/// Messages to read before planning `target` at `now`.
pub(crate) fn reach(target: CleanupTarget, now: Timestamp) -> Reach {
    match target {
        CleanupTarget::ChannelMessages { channel_id }
        | CleanupTarget::ChannelFiles { channel_id } => Reach::Channel(channel_id, None),
        CleanupTarget::FilesOlderThan { days } => {
            Reach::FilesBefore(cutoff(now, cleanup_days(days)))
        }
        CleanupTarget::File { file_id } => Reach::File(file_id),
        // Provisional (T119): refused before planning until T126.
        CleanupTarget::DirectMessagesOlderThan { .. } => Reach::Nothing,
        CleanupTarget::Retention {
            channel_id,
            keep_files,
            keep_messages,
        } => {
            let files = retention_cutoff(now, keep_files);
            let messages = retention_cutoff(now, keep_messages);
            match files.max(messages) {
                Some(before) => Reach::Channel(channel_id, Some(before)),
                None => Reach::Nothing,
            }
        }
    }
}

/// Does `target` back up the database before removing anything? Only
/// emptying a channel does (F257): the retention, run every hour, and the
/// cleanups of files do not.
pub(crate) fn backs_up(target: CleanupTarget) -> bool {
    match target {
        CleanupTarget::ChannelMessages { .. } => true,
        CleanupTarget::ChannelFiles { .. }
        | CleanupTarget::FilesOlderThan { .. }
        | CleanupTarget::File { .. }
        | CleanupTarget::DirectMessagesOlderThan { .. }
        | CleanupTarget::Retention { .. } => false,
    }
}

/// Messages read per transaction by a retention: a long channel does not
/// hold the database.
pub(crate) const RETENTION_BATCH: usize = 1000;

/// Messages read per transaction for `target`; `None`: all in one. Only the
/// retention works by pages; emptying a channel stays one transaction,
/// after its backup.
pub(crate) fn batch_size(target: CleanupTarget) -> Option<usize> {
    match target {
        CleanupTarget::Retention { .. } => Some(RETENTION_BATCH),
        CleanupTarget::ChannelMessages { .. }
        | CleanupTarget::ChannelFiles { .. }
        | CleanupTarget::FilesOlderThan { .. }
        | CleanupTarget::File { .. }
        | CleanupTarget::DirectMessagesOlderThan { .. } => None,
    }
}

/// What happens to one message.
enum Fate {
    Stays,
    Deleted,
    Stripped(Vec<FileId>),
}

/// Rule of `target` at `now` for one message.
fn fate(target: CleanupTarget, now: Timestamp, message: &Candidate) -> Fate {
    let older = |before: Option<Timestamp>| before.is_some_and(|at| message.created_at < at);
    let all_files = || message.files.iter().map(|(id, _)| *id).collect();
    let removed: Vec<FileId> = match target {
        CleanupTarget::ChannelMessages { channel_id } if message.channel == channel_id => {
            return Fate::Deleted;
        }
        CleanupTarget::ChannelFiles { channel_id } if message.channel == channel_id => all_files(),
        CleanupTarget::FilesOlderThan { days } if older(Some(cutoff(now, cleanup_days(days)))) => {
            all_files()
        }
        CleanupTarget::File { file_id } => {
            let own = message.files.iter().filter(|(id, _)| *id == file_id);
            own.map(|(id, _)| *id).collect()
        }
        CleanupTarget::Retention {
            channel_id,
            keep_files,
            keep_messages,
        } if message.channel == channel_id && !message.pinned => {
            if older(retention_cutoff(now, keep_messages)) {
                return Fate::Deleted;
            }
            if older(retention_cutoff(now, keep_files)) {
                all_files()
            } else {
                Vec::new()
            }
        }
        CleanupTarget::ChannelMessages { .. }
        | CleanupTarget::ChannelFiles { .. }
        | CleanupTarget::FilesOlderThan { .. }
        | CleanupTarget::DirectMessagesOlderThan { .. }
        | CleanupTarget::Retention { .. } => Vec::new(),
    };
    if removed.is_empty() {
        Fate::Stays
    } else if !message.has_text && removed.len() == message.files.len() {
        Fate::Deleted
    } else {
        Fate::Stripped(removed)
    }
}

/// What `target` removes at `now` among `candidates`, read according to
/// [`reach`].
pub(crate) fn plan(target: CleanupTarget, now: Timestamp, candidates: &[Candidate]) -> Selection {
    let mut selection = Selection::default();
    for message in candidates {
        let size_of = |id: &FileId| {
            let file = message.files.iter().find(|(file, _)| file == id);
            file.map_or(0, |(_, size)| *size)
        };
        let gone = match fate(target, now, message) {
            Fate::Stays => continue,
            Fate::Deleted => {
                selection.deleted.push((message.channel, message.id));
                selection.count.messages += 1;
                message.files.iter().map(|(id, _)| *id).collect()
            }
            Fate::Stripped(files) => {
                let gone = files.clone();
                selection
                    .stripped
                    .push((message.channel, message.id, files));
                gone
            }
        };
        selection.count.files += gone.len() as u64;
        let bytes = gone.iter().map(size_of).fold(0_u64, u64::saturating_add);
        selection.count.bytes = selection.count.bytes.saturating_add(bytes);
    }
    selection
}

#[cfg(test)]
mod tests;
