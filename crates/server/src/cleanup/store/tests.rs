//! Each scenario runs on both storages: what the plan announces is what
//! leaves (F247, F256 to F258).

use disvoice_protocol::{
    AdminToken, ChannelAudience, ChannelFormatting, ChannelKind, ChannelName, CleanupCount, Days,
    FileId, FileName, FilePolicy, FileSize, HistoryMode, MessageBody, Nickname, Position,
    PublicKey, Retention, ServerName, UploadContent, UploadSpec, UserId,
};
use sha2::{Digest, Sha256};

use super::*;
use crate::auth::login::UserWriter;
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
use crate::chat::{MessageDraft, PinWriter};
use crate::cleanup::plan::batch_size;
use crate::files::{BlobHash, BlobIndex, Part, UploadDraft, UploadWriter};
use crate::layout::{ChannelDraft, ChannelWriter};
use crate::rights::SessionKey;
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

const DAY: i64 = 24 * 60 * 60 * 1000;
const NOW: Timestamp = Timestamp(100 * DAY);

trait Store:
    CleanupStore + UserWriter + ChannelWriter + UploadWriter + BlobIndex + PinWriter + BootstrapStore
{
}
impl<S> Store for S where
    S: CleanupStore
        + UserWriter
        + ChannelWriter
        + UploadWriter
        + BlobIndex
        + PinWriter
        + BootstrapStore
{
}

/// Cleans `target` at `NOW` for nobody online, by pages of `batch`.
fn run<S: Store>(
    store: &mut S,
    target: CleanupTarget,
    batch: Option<usize>,
    backups: &Path,
) -> Result<Removed, CleanError> {
    let job = Job {
        target,
        now: NOW,
        watchers: &[],
        batch,
    };
    clean(store, &job, backups)
}

/// Store with a user and two channels.
struct Fixture<S> {
    store: S,
    author: UserId,
    channels: [ChannelId; 2],
    next_blob: u8,
}

fn fixture<S: Store>(mut store: S) -> Fixture<S> {
    let settings = InitialSettings {
        name: ServerName::new("Serveur").unwrap(),
        password: None,
        admin_token: AdminToken::from_bytes([1; 16]),
        now: Timestamp(0),
    };
    store
        .initialize(&settings, &InitialLayout::default())
        .unwrap();
    let nickname = Nickname::new("alice").unwrap();
    let key = PublicKey::from_bytes([1; 32]);
    let author = store.create_user(&key, &nickname, Timestamp(0)).unwrap().id;
    let channel = |store: &mut S, index: u32| {
        let draft = ChannelDraft {
            category_id: None,
            name: ChannelName::new(format!("salon{index}")).unwrap(),
            kind: ChannelKind::Text,
            position: Position(index),
            history: HistoryMode::Full,
            audience: ChannelAudience::Everyone,
            formatting: ChannelFormatting::Enabled,
            files: FilePolicy::Everyone,
            keep_files: Retention::Forever,
            keep_messages: Retention::Forever,
        };
        store.insert_channel(&draft).unwrap()
    };
    let channels = [channel(&mut store, 0), channel(&mut store, 1)];
    Fixture {
        store,
        author,
        channels,
        next_blob: 0,
    }
}

impl<S: Store> Fixture<S> {
    /// Message of channel `channel` sent `age` before `NOW`, with or without
    /// text, carrying files of these sizes.
    fn post(&mut self, channel: usize, age: i64, text: bool, sizes: &[u64]) -> MessageId {
        let owner = SessionKey {
            user: self.author,
            serial: 1,
        };
        let mut uploads = Vec::new();
        for size in sizes {
            let spec = UploadSpec {
                name: FileName::new("fichier.bin").unwrap(),
                size: FileSize::new(*size).unwrap(),
                content: UploadContent::File,
            };
            let draft = UploadDraft {
                owner,
                destination: crate::files::Destination::Channel(self.channels[channel]),
                spec,
                expires_at: Timestamp(i64::MAX),
            };
            let upload = self.store.insert_upload(&draft).unwrap();
            self.next_blob += 1;
            let hash = BlobHash::finish(Sha256::new().chain_update([self.next_blob]));
            self.store
                .record_part(
                    upload,
                    Part::File,
                    (&hash, *size),
                    crate::files::Signature::Other,
                )
                .unwrap();
            uploads.push(upload);
        }
        let draft = MessageDraft {
            channel_id: self.channels[channel],
            author_id: self.author,
            body: text.then(|| MessageBody::new("bonjour").unwrap()),
            created_at: Timestamp(NOW.0 - age),
            reply_to: None,
        };
        let message = self.store.insert_message(&draft).unwrap();
        self.store.attach(message, &uploads).unwrap();
        message
    }

    fn files_of(&self, message: MessageId) -> Vec<FileId> {
        let found = self.store.message(message).unwrap();
        let attachments = found.map(|m| m.content.attachments().to_vec());
        attachments
            .unwrap_or_default()
            .iter()
            .map(|a| a.id)
            .collect()
    }

    fn exists(&self, message: MessageId) -> bool {
        self.store.message(message).unwrap().is_some()
    }
}

fn count(messages: u64, files: u64, bytes: u64) -> CleanupCount {
    CleanupCount {
        messages,
        files,
        bytes,
    }
}

/// Plans then cleans: the plan announces exactly what leaves.
fn plan_then_clean<S: Store>(
    fixture: &mut Fixture<S>,
    target: CleanupTarget,
    backups: &Path,
) -> Removed {
    let planned = preview(&fixture.store, target, NOW).unwrap().count;
    let removed = run(&mut fixture.store, target, batch_size(target), backups).unwrap();
    assert_eq!(planned, removed.count, "{target:?}");
    removed
}

fn files_of_a_channel_and_of_a_message<S: Store>(store: S) {
    let backups = tempfile::tempdir().unwrap();
    let mut f = fixture(store);
    let texted = f.post(0, 0, true, &[10, 20]);
    let bare = f.post(0, 0, false, &[30]);
    let other = f.post(1, 0, false, &[40, 50]);
    let channel_id = f.channels[0];
    let target = CleanupTarget::ChannelFiles { channel_id };
    let removed = plan_then_clean(&mut f, target, backups.path());
    assert_eq!(removed.count, count(1, 3, 60));
    assert!(f.exists(texted) && f.files_of(texted).is_empty());
    assert!(
        !f.exists(bare),
        "a message without text loses its last file"
    );
    let reset = BTreeMap::from([(channel_id, Notice::Reset)]);
    assert_eq!(removed.notices, reset, "several messages: a reset");
    // One file of a message without text that keeps another.
    let file_id = f.files_of(other)[0];
    let removed = plan_then_clean(&mut f, CleanupTarget::File { file_id }, backups.path());
    assert_eq!(removed.count, count(0, 1, 40));
    let notices: Vec<&Notice> = removed.notices.values().collect();
    assert!(matches!(notices[..], [Notice::Edited(_)]));
    let file_id = f.files_of(other)[0];
    let removed = plan_then_clean(&mut f, CleanupTarget::File { file_id }, backups.path());
    assert_eq!(removed.count, count(1, 1, 50));
    assert!(!f.exists(other));
    let gone = run(
        &mut f.store,
        CleanupTarget::File { file_id },
        None,
        backups.path(),
    );
    assert!(matches!(gone, Err(CleanError::NotFound)));
    assert_eq!(std::fs::read_dir(backups.path()).unwrap().count(), 0);
    assert_eq!(f.store.take_unreferenced().unwrap().len(), 5);
}

#[test]
fn files_of_a_channel_and_of_a_message_on_both_stores() {
    files_of_a_channel_and_of_a_message(MemoryStore::default());
    files_of_a_channel_and_of_a_message(SqliteStore::open_in_memory().unwrap());
}

fn old_files_and_emptied_channel<S: Store>(store: S) {
    let backups = tempfile::tempdir().unwrap();
    let mut f = fixture(store);
    let young = f.post(0, 7 * DAY, true, &[10]);
    let old = f.post(1, 7 * DAY + 1, true, &[20]);
    let pinned = f.post(0, 0, true, &[]);
    f.store.insert_pin(pinned).unwrap();
    let days = Days::new(7).unwrap();
    let removed = plan_then_clean(
        &mut f,
        CleanupTarget::FilesOlderThan { days },
        backups.path(),
    );
    assert_eq!(removed.count, count(0, 1, 20));
    assert!(f.files_of(old).is_empty() && f.files_of(young).len() == 1);
    // Emptying a channel takes pinned messages too, after a backup.
    let channel_id = f.channels[0];
    let target = CleanupTarget::ChannelMessages { channel_id };
    let removed = plan_then_clean(&mut f, target, backups.path());
    assert_eq!(removed.count, count(2, 1, 10));
    assert!(!f.exists(pinned) && !f.exists(young) && f.exists(old));
    assert_eq!(std::fs::read_dir(backups.path()).unwrap().count(), 1);
    // Nothing left: no other backup.
    plan_then_clean(&mut f, target, backups.path());
    assert_eq!(std::fs::read_dir(backups.path()).unwrap().count(), 1);
}

#[test]
fn old_files_and_emptied_channel_on_both_stores() {
    old_files_and_emptied_channel(MemoryStore::default());
    old_files_and_emptied_channel(SqliteStore::open_in_memory().unwrap());
}

fn retention_spares_pinned_messages<S: Store>(store: S) {
    let backups = tempfile::tempdir().unwrap();
    let mut f = fixture(store);
    let hour = DAY / 24;
    let recent = f.post(0, 7 * DAY - hour, true, &[10]);
    let old = f.post(0, 7 * DAY + hour, true, &[20]);
    let pinned = f.post(0, 30 * DAY, false, &[30]);
    f.store.insert_pin(pinned).unwrap();
    let elsewhere = f.post(1, 30 * DAY, true, &[]);
    let target = CleanupTarget::Retention {
        channel_id: f.channels[0],
        keep_files: Retention::Days7,
        keep_messages: Retention::Days7,
    };
    let removed = plan_then_clean(&mut f, target, backups.path());
    assert_eq!(removed.count, count(1, 1, 20));
    assert!(f.exists(recent) && !f.exists(old));
    assert!(f.exists(pinned) && f.files_of(pinned).len() == 1);
    assert!(f.exists(elsewhere));
    assert_eq!(std::fs::read_dir(backups.path()).unwrap().count(), 0);
}

#[test]
fn retention_spares_pinned_messages_on_both_stores() {
    retention_spares_pinned_messages(MemoryStore::default());
    retention_spares_pinned_messages(SqliteStore::open_in_memory().unwrap());
}

/// F257: the backup fails, nothing leaves.
fn a_failed_backup_removes_nothing<S: Store>(store: S) {
    let backups = tempfile::tempdir().unwrap();
    // A file where the backup folder should be: the backup cannot be made.
    let blocked = backups.path().join("backups");
    std::fs::write(&blocked, b"not a folder").unwrap();
    let mut f = fixture(store);
    let message = f.post(0, 0, true, &[10]);
    let target = CleanupTarget::ChannelMessages {
        channel_id: f.channels[0],
    };
    let failed = run(&mut f.store, target, None, &blocked);
    assert!(matches!(failed, Err(CleanError::Backup(_))), "{failed:?}");
    assert!(f.exists(message) && f.files_of(message).len() == 1);
}

#[test]
fn a_failed_backup_removes_nothing_on_both_stores() {
    a_failed_backup_removes_nothing(MemoryStore::default());
    a_failed_backup_removes_nothing(SqliteStore::open_in_memory().unwrap());
}

/// F258: a retention read by pages removes the same as in one go, spared
/// messages included in the pages.
fn retention_by_pages<S: Store>(store: S) {
    let backups = tempfile::tempdir().unwrap();
    let mut f = fixture(store);
    let mut old = Vec::new();
    for index in 0..7 {
        let message = f.post(0, 30 * DAY, index % 2 == 0, &[5]);
        if index % 3 == 0 {
            f.store.insert_pin(message).unwrap();
        } else {
            old.push(message);
        }
    }
    let young = f.post(0, DAY, true, &[5]);
    let target = CleanupTarget::Retention {
        channel_id: f.channels[0],
        keep_files: Retention::Days7,
        keep_messages: Retention::Days7,
    };
    let planned = preview(&f.store, target, NOW).unwrap().count;
    let removed = run(&mut f.store, target, Some(2), backups.path()).unwrap();
    assert_eq!(removed.count, planned);
    assert_eq!(removed.count, count(4, 4, 20));
    assert!(old.iter().all(|message| !f.exists(*message)));
    assert!(f.exists(young));
    let reset = BTreeMap::from([(f.channels[0], Notice::Reset)]);
    assert_eq!(removed.notices, reset);
}

#[test]
fn retention_by_pages_on_both_stores() {
    retention_by_pages(MemoryStore::default());
    retention_by_pages(SqliteStore::open_in_memory().unwrap());
}

/// The readers whose unread counts change are named; the others, and the
/// channels they do not read, are not.
fn unread_counts_that_change<S: Store>(store: S) {
    let backups = tempfile::tempdir().unwrap();
    let mut f = fixture(store);
    let key = PublicKey::from_bytes([2; 32]);
    let nickname = Nickname::new("bob").unwrap();
    let bob = f
        .store
        .create_user(&key, &nickname, Timestamp(0))
        .unwrap()
        .id;
    f.post(0, 0, true, &[]);
    f.post(1, 0, true, &[]);
    let watcher = |user, channels: Vec<ChannelId>| Watcher {
        user,
        floor: HistoryFloor::new(0),
        channels,
    };
    let watchers = [
        watcher(bob, vec![f.channels[0]]),
        watcher(f.author, f.channels.to_vec()),
        watcher(bob, vec![f.channels[1]]),
    ];
    let job = Job {
        target: CleanupTarget::ChannelMessages {
            channel_id: f.channels[0],
        },
        now: NOW,
        watchers: &watchers,
        batch: None,
    };
    let removed = clean(&mut f.store, &job, backups.path()).unwrap();
    assert_eq!(removed.refreshed, [bob], "only the reader of the channel");
}

#[test]
fn unread_counts_that_change_on_both_stores() {
    unread_counts_that_change(MemoryStore::default());
    unread_counts_that_change(SqliteStore::open_in_memory().unwrap());
}
