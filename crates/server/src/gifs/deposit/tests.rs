//! The rules of the drop folder without disk nor database, then its
//! transaction on both storages (memory and SQLite).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use disvoice_protocol::{
    AdminToken, FileSize, GifId, GifLibraryState, MaxFileSize, PixelSize, QuotaBytes, ServerName,
    StorageLimits, Timestamp,
};
use sha2::{Digest, Sha256};

use super::rules::{
    Blocked, Found, Known, Memory, Refusal, Settled, Tally, admissible, is_hidden, library_name,
    screen,
};
use super::store::{Admission, DepositStore, Dropped, Out, admit};
use crate::administration::{LimitsWriter, SettingsWriter};
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
use crate::files::{BlobHash, BlobIndex, UsageReader, default_limits};
use crate::gifs::{GifEntry, LibraryAdmin, Presence, Removed};
use crate::provisioning::Atomic;
use crate::server_info::SettingsStore;
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

const MAX: u64 = 1_048_576;

fn found(path: &str, size: u64, at: u64) -> Found {
    Found {
        relative: PathBuf::from(path),
        size,
        modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(at)),
    }
}

fn name_of(path: &str) -> String {
    library_name(Path::new(path)).unwrap().as_str().to_owned()
}

/// F274: the file name without its extension, preceded by its sub-folders.
#[test]
fn a_dropped_gif_is_named_after_its_path() {
    assert_eq!(name_of("chat.gif"), "chat");
    assert_eq!(name_of("memes/chat-qui-danse.gif"), "memes/chat-qui-danse");
    assert_eq!(name_of("a/b/c.d.gif"), "a/b/c.d");
    assert_eq!(name_of("sans extension"), "sans extension");
    assert_eq!(name_of(""), "GIF");
    let long = format!("{}/x.gif", "é".repeat(80));
    assert_eq!(name_of(&long).chars().count(), 64);
}

#[test]
fn hidden_entries_are_left_out() {
    assert!(is_hidden(".DS_Store".as_ref()));
    assert!(is_hidden("._chat.gif".as_ref()));
    assert!(!is_hidden("chat.gif".as_ref()));
}

/// The paths a sweep looks at.
fn planned(memory: &mut Memory, files: &[Found]) -> Vec<Found> {
    let examined = memory.plan(files.to_vec(), MAX).into_iter();
    examined.map(|file| file.found).collect()
}

/// A new or changed file waits one sweep; one kept out for good is not
/// looked at again unless it changes, or the maximum size changes.
#[test]
fn a_file_is_looked_at_once_it_stops_changing() {
    let mut memory = Memory::default();
    let file = found("chat.gif", 10, 1);
    assert_eq!(planned(&mut memory, std::slice::from_ref(&file)), []);
    let again = planned(&mut memory, std::slice::from_ref(&file));
    assert_eq!(again, std::slice::from_ref(&file));
    memory.settle(&file, Settled::Done, None);
    assert_eq!(planned(&mut memory, std::slice::from_ref(&file)), []);
    let changed = found("chat.gif", 11, 2);
    assert_eq!(planned(&mut memory, std::slice::from_ref(&changed)), []);
    let again = planned(&mut memory, std::slice::from_ref(&changed));
    assert_eq!(again, [changed]);
    // Gone, then back: waits again.
    assert_eq!(planned(&mut memory, &[]), []);
    assert_eq!(planned(&mut memory, std::slice::from_ref(&file)), []);
}

#[test]
fn each_settled_state_has_its_verdict() {
    let file = found("a.gif", 10, 1);
    let mut memory = Memory::default();
    let mut after = |settled: Settled, max: u64| {
        memory.settle(&file, settled, None);
        memory.plan(vec![file.clone()], max).len()
    };
    assert_eq!(after(Settled::Blocked, MAX), 1, "for now: again");
    assert_eq!(after(Settled::NotAGif, MAX), 0);
    assert_eq!(after(Settled::Unreadable, MAX), 0);
    assert_eq!(after(Settled::TooLarge(MAX), MAX), 0);
    assert_eq!(after(Settled::TooLarge(MAX), MAX + 1), 1, "maximum raised");
}

/// A file kept out for now keeps its content and the size of its thumbnail
/// for its version: the next sweeps neither read nor decode it again; once
/// it changes, it is read again.
#[test]
fn a_blocked_file_is_not_read_again_while_unchanged() {
    let mut memory = Memory::default();
    let file = found("chat.gif", 10, 1);
    let known = Known {
        content: hash_of(b"chat"),
        thumbnail: Some(1_234),
    };
    memory.settle(&file, Settled::Blocked, Some(known.clone()));
    let examined = memory.plan(vec![file.clone()], MAX);
    assert_eq!(examined.len(), 1);
    assert_eq!(examined[0].known, Some(known), "with its thumbnail size");
    let changed = found("chat.gif", 10, 2);
    assert!(memory.plan(vec![changed.clone()], MAX).is_empty(), "waits");
    let examined = memory.plan(vec![changed], MAX);
    assert_eq!(examined[0].known, None, "read again");
}

fn limits(max: u64, total: Option<u64>) -> StorageLimits {
    StorageLimits {
        max_file_bytes: MaxFileSize::new(max).unwrap(),
        total_quota_bytes: total.map(|bytes| QuotaBytes::new(bytes).unwrap()),
        ..default_limits()
    }
}

/// R9: library enabled, at least a signature, the maximum size of a file
/// and the total quota, exactly full accepted, one byte more refused; never
/// the member quota.
#[test]
fn the_rules_of_an_upload_apply_to_a_dropped_gif() {
    let on = GifLibraryState::Enabled;
    let state = (on, limits(MAX, Some(500)));
    assert_eq!(admissible(state, 400, (90, 10)), Ok(()));
    let full = Err(Refusal::Blocked(Blocked::QuotaFull));
    assert_eq!(admissible(state, 400, (91, 10)), full);
    assert_eq!(admissible((on, limits(MAX, None)), 0, (MAX, 0)), Ok(()));
    let large = admissible((on, limits(MAX, None)), 0, (MAX + 1, 0));
    assert_eq!(large, Err(Refusal::TooLarge(MAX)));
    assert_eq!(admissible(state, 0, (6, 0)), Ok(()));
    assert_eq!(admissible(state, 0, (5, 0)), Err(Refusal::NotAGif));
    let off = admissible((GifLibraryState::Disabled, limits(MAX, None)), 0, (10, 0));
    assert_eq!(off, Err(Refusal::Blocked(Blocked::Disabled)));
    let member = StorageLimits {
        member_quota_bytes: QuotaBytes::new(1).ok(),
        ..limits(MAX, None)
    };
    assert_eq!(admissible((on, member), 0, (100, 0)), Ok(()));
}

/// Before reading a file, a sweep only screens what it can know: the
/// state, a signature's length and the maximum size; the quota is asked
/// once the content is known (a known content is not refused for it).
#[test]
fn a_sweep_screens_without_the_quota() {
    let on = GifLibraryState::Enabled;
    let full = (on, limits(MAX, Some(1)));
    assert_eq!(screen(full, 100), Ok(()));
    assert_eq!(screen(full, MAX + 1), Err(Refusal::TooLarge(MAX)));
    assert_eq!(screen(full, 5), Err(Refusal::NotAGif));
    let off = (GifLibraryState::Disabled, limits(MAX, None));
    assert_eq!(screen(off, 100), Err(Refusal::Blocked(Blocked::Disabled)));
}

#[test]
fn a_sweep_logs_one_summary_line_at_most() {
    let mut tally = Tally::default();
    assert_eq!(tally.line(), None);
    tally.add(Blocked::QuotaFull);
    tally.add(Blocked::QuotaFull);
    let line = tally.line().unwrap();
    assert!(
        line.contains("2 files waiting") && line.contains("quota"),
        "{line}"
    );
    tally.add(Blocked::Disabled);
    let line = tally.line().unwrap();
    assert!(line.contains("1 files not looked at") && line.contains("disabled"));
}

/// Identifier of a GIF of the library, by name.
trait Ids {
    fn id_of(&self, name: &str) -> GifId;
}

impl Ids for MemoryStore {
    fn id_of(&self, name: &str) -> GifId {
        let counts = self.library_counts().into_iter();
        let mut found = counts.filter(|(named, _, _)| named == name);
        found.next().unwrap().1
    }
}

impl Ids for SqliteStore {
    fn id_of(&self, name: &str) -> GifId {
        let page = self.library_page(None, None, 100).unwrap().into_iter();
        let mut found = page.filter(|ranked| ranked.item.name.as_str() == name);
        found.next().unwrap().item.id
    }
}

trait Store:
    Ids
    + DepositStore
    + LibraryAdmin
    + SettingsStore
    + SettingsWriter
    + LimitsWriter
    + UsageReader
    + BlobIndex
    + Atomic
{
}
impl<S> Store for S where
    S: Ids
        + DepositStore
        + LibraryAdmin
        + SettingsStore
        + SettingsWriter
        + LimitsWriter
        + UsageReader
        + BlobIndex
        + Atomic
{
}

fn initialized<S: BootstrapStore>(mut store: S) -> S {
    let settings = InitialSettings {
        name: ServerName::new("Serveur").unwrap(),
        password: None,
        admin_token: AdminToken::from_bytes([1; 16]),
        now: Timestamp(0),
    };
    store
        .initialize(&settings, &InitialLayout::default())
        .unwrap();
    store
}

fn hash_of(bytes: &[u8]) -> BlobHash {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    BlobHash::finish(hasher)
}

fn dropped(content: &str, size: u64) -> Dropped {
    Dropped {
        entry: GifEntry {
            name: library_name(Path::new(content)).unwrap(),
            file: hash_of(content.as_bytes()),
            thumbnail: hash_of(b"placeholder"),
            size: FileSize::new(size).unwrap(),
            width: PixelSize::new(240).unwrap(),
            height: PixelSize::new(240).unwrap(),
        },
        thumbnail_size: 10,
    }
}

/// F274 in one transaction: new → imported once; again → known; disabled
/// or quota full → refused, its contents left unreferenced (erased by the
/// sweep of the contents); removed by an admin → stays out.
fn admission_journey<S: Store>(mut store: S) {
    let chat = dropped("chat", 90);
    assert_eq!(admit(&mut store, &chat).unwrap(), Admission::Imported);
    assert_eq!(
        admit(&mut store, &chat).unwrap(),
        Admission::Out(Out::Known)
    );
    assert_eq!(store.stored_bytes().unwrap(), 100);
    store.set_gif_library(GifLibraryState::Disabled).unwrap();
    let off = Admission::Out(Out::Refused(Refusal::Blocked(Blocked::Disabled)));
    assert_eq!(admit(&mut store, &dropped("chien", 50)).unwrap(), off);
    store.set_gif_library(GifLibraryState::Enabled).unwrap();
    store.set_storage_limits(limits(MAX, Some(149))).unwrap();
    let full = Admission::Out(Out::Refused(Refusal::Blocked(Blocked::QuotaFull)));
    assert_eq!(admit(&mut store, &dropped("chien", 50)).unwrap(), full);
    assert_eq!(store.take_unreferenced().unwrap(), [hash_of(b"chien")]);
    store.set_storage_limits(limits(MAX, Some(160))).unwrap();
    let chien = dropped("chien", 50);
    assert_eq!(admit(&mut store, &chien).unwrap(), Admission::Imported);
    assert!(store.take_unreferenced().unwrap().is_empty());
    assert!(store.knows_gif(&chien.entry.file).unwrap());
    removed_stays_out(&mut store, &chien);
}

/// Removed by an admin: the folder does not bring it back, an import does.
/// A known content is known before the quota is asked: not refused for it.
fn removed_stays_out<S: Store>(store: &mut S, chien: &Dropped) {
    store.set_storage_limits(limits(MAX, Some(1))).unwrap();
    let id = store.id_of("chien");
    assert_eq!(store.remove_gif(&id).unwrap(), Presence::Found);
    assert_eq!(admit(store, chien).unwrap(), Admission::Out(Out::Known));
    assert_eq!(store.remove_gif(&id).unwrap(), Presence::Missing);
    store.import_gif(&chien.entry, Removed::Revive).unwrap();
    assert_eq!(store.remove_gif(&id).unwrap(), Presence::Found);
}

#[test]
fn admission_journey_in_memory() {
    admission_journey(initialized(MemoryStore::default()));
}

#[test]
fn admission_journey_in_sqlite() {
    admission_journey(initialized(SqliteStore::open_in_memory().unwrap()));
}
