//! Who may leave a note, read when it is written (F539): same scenarios in
//! memory and in SQLite.

use disvoice_protocol::{
    BanExpiry, ChannelAudience, ChannelFormatting, ChannelKind, ChannelName, EntryNote, FilePolicy,
    HistoryMode, MessageContent, Nickname, PlaybackMedia, PlaybackOutcome, Position, PreviewTitle,
    PublicKey, Retention, VideoId,
};

use super::*;
use crate::auth::login::UserWriter;
use crate::layout::{ChannelDraft, ChannelWriter};
use crate::moderation::{AdminKeys, BanRecord, BanWriter};
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

trait Store:
    UserDirectory
    + RoleLookup
    + BanLookup
    + ChannelLookup
    + MessageReader
    + NoteWriter
    + Atomic
    + UserWriter
    + ChannelWriter
    + AdminKeys
    + BanWriter
{
}
impl<S> Store for S where
    S: UserDirectory
        + RoleLookup
        + BanLookup
        + ChannelLookup
        + MessageReader
        + NoteWriter
        + Atomic
        + UserWriter
        + ChannelWriter
        + AdminKeys
        + BanWriter
{
}

const NOW: Timestamp = Timestamp(1_000);

fn alice_key() -> PublicKey {
    PublicKey::from_bytes([1; 32])
}

fn channel<S: Store>(store: &mut S, name: &str, audience: ChannelAudience) -> ChannelId {
    let draft = ChannelDraft {
        category_id: None,
        name: ChannelName::new(name).unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
        history: HistoryMode::Full,
        audience,
        formatting: ChannelFormatting::Enabled,
        files: FilePolicy::Everyone,
        keep_files: Retention::Forever,
        keep_messages: Retention::Forever,
    };
    store.insert_channel(&draft).unwrap()
}

/// Alice, a public channel and a reserved one.
fn prepare<S: Store>(store: &mut S) -> (UserId, ChannelId, ChannelId) {
    let nickname = Nickname::new("alice").unwrap();
    let alice = store
        .create_user(&alice_key(), &nickname, Timestamp(0))
        .unwrap();
    let public = channel(store, "public", ChannelAudience::Everyone);
    let reserved = channel(store, "réservé", ChannelAudience::Admins);
    (alice.id, public, reserved)
}

fn draft(author_id: UserId, channel_id: ChannelId) -> NoteDraft {
    NoteDraft {
        channel_id,
        author_id,
        note: PlaybackNote::Entry(EntryNote {
            media: PlaybackMedia::Music,
            video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
            title: PreviewTitle::new("Un titre").unwrap(),
            outcome: PlaybackOutcome::Failed,
        }),
        created_at: NOW,
    }
}

/// Leaves a note; is it in the channel, alone after those before it?
fn left<S: Store>(store: &mut S, author: UserId, channel: ChannelId) -> bool {
    let count = |store: &S| {
        store
            .messages_before(channel, None, None, 50)
            .unwrap()
            .len()
    };
    let before = count(store);
    let written = write(store, &draft(author, channel)).unwrap();
    assert_eq!(count(store) - before, usize::from(written.is_some()));
    written.is_some()
}

fn a_note_is_signed_by_who_launched<S: Store>(mut store: S) {
    let (alice, public, _) = prepare(&mut store);
    let sent = write(&mut store, &draft(alice, public)).unwrap().unwrap();
    assert_eq!((sent.author_id, sent.channel_id), (alice, public));
    assert_eq!(sent.created_at, NOW);
    let note = draft(alice, public).note;
    assert_eq!(sent.content, MessageContent::Playback(note));
}

/// F539: the right to write is that of the moment of the note.
fn no_note_without_the_right_to_write<S: Store>(mut store: S) {
    let (alice, public, reserved) = prepare(&mut store);
    assert!(left(&mut store, alice, public));
    assert!(!left(&mut store, alice, reserved));
    store.add_admin_key(&alice_key(), NOW).unwrap();
    assert!(left(&mut store, alice, reserved));
    store.remove_admin_key(&alice_key()).unwrap();
    assert!(!left(&mut store, alice, reserved));
    assert!(!left(&mut store, alice, ChannelId::new(99).unwrap()));
    assert!(!left(&mut store, UserId::new(99).unwrap(), public));
}

/// A banned member no longer writes; once the ban is over, they do.
fn no_note_of_a_banned_member<S: Store>(mut store: S) {
    let (alice, public, _) = prepare(&mut store);
    for (expiry, expected) in [
        (BanExpiry::Permanent, false),
        (
            BanExpiry::Until {
                at: Timestamp(1_001),
            },
            false,
        ),
        (BanExpiry::Until { at: NOW }, true),
    ] {
        let ban = BanRecord {
            public_key: alice_key(),
            banned_by: None,
            created_at: Timestamp(0),
            expiry,
        };
        store.record_ban(&ban).unwrap();
        assert_eq!(left(&mut store, alice, public), expected, "{expiry:?}");
    }
}

#[test]
fn a_note_is_signed_by_who_launched_in_memory() {
    a_note_is_signed_by_who_launched(MemoryStore::default());
}

#[test]
fn a_note_is_signed_by_who_launched_in_sqlite() {
    a_note_is_signed_by_who_launched(SqliteStore::open_in_memory().unwrap());
}

#[test]
fn no_note_without_the_right_to_write_in_memory() {
    no_note_without_the_right_to_write(MemoryStore::default());
}

#[test]
fn no_note_without_the_right_to_write_in_sqlite() {
    no_note_without_the_right_to_write(SqliteStore::open_in_memory().unwrap());
}

#[test]
fn no_note_of_a_banned_member_in_memory() {
    no_note_of_a_banned_member(MemoryStore::default());
}

#[test]
fn no_note_of_a_banned_member_in_sqlite() {
    no_note_of_a_banned_member(SqliteStore::open_in_memory().unwrap());
}
