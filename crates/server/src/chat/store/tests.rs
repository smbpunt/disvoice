//! Each scenario runs on both storages: memory and SQLite.

mod anchors;
mod gifs;
mod history_pins;
mod mentions;
mod message_rights;
mod notes;
mod pins;
mod policies;
mod reactions;
mod replies;
mod search;

use disvoice_protocol::{
    ChannelAudience, ChannelKind, ChannelName, HistoryAnchor, HistoryMode, HistoryState,
    MentionSet, Nickname, Position, PublicKey,
};

use super::*;
use crate::auth::login::{UserRecord, UserWriter};
use crate::chat::{
    AttachmentWriter, MessageChange, PinReader, PinWriter, ReactionReader, ReactionWriter,
};
use crate::files::{BlobIndex, FileReader, UploadReader, UploadWriter, UsageReader};
use crate::gifs::GifIntake;
use crate::layout::{ChannelDraft, ChannelWriter};
use crate::link_preview::settings::{PreviewSettingsReader, PreviewSettingsWriter};
use crate::link_preview::store::{PreviewLookup, PreviewRemover, PreviewSubjects};
use crate::moderation::AdminKeys;
use crate::roles::RolesReader;
use crate::server_info::SettingsStore;
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

trait Store:
    ChannelLookup
    + ConversationActivity
    + MessageReader
    + MessageWriter
    + ReadStateStore
    + MentionDirectory
    + Atomic
    + ReactionReader
    + ReactionWriter
    + PinReader
    + PinWriter
    + AttachmentWriter
    + FileReader
    + UploadReader
    + UploadWriter
    + UsageReader
    + SettingsStore
    + GifIntake
    + BlobIndex
    + PreviewLookup
    + PreviewSubjects
    + PreviewRemover
    + PreviewSettingsReader
    + PreviewSettingsWriter
    + RolesReader
    + AdminKeys
{
}
impl<S> Store for S where
    S: ChannelLookup
        + ConversationActivity
        + MessageReader
        + MessageWriter
        + ReadStateStore
        + MentionDirectory
        + Atomic
        + ReactionReader
        + ReactionWriter
        + PinReader
        + PinWriter
        + AttachmentWriter
        + FileReader
        + UploadReader
        + UploadWriter
        + UsageReader
        + SettingsStore
        + GifIntake
        + BlobIndex
        + PreviewLookup
        + PreviewSubjects
        + PreviewRemover
        + PreviewSettingsReader
        + PreviewSettingsWriter
        + RolesReader
        + AdminKeys
{
}

/// The edit, its message only: what becomes of the preview is tested in
/// `link_preview::store_tests`.
fn edit<S: Store>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
    change: &MessageChange,
    now: Timestamp,
) -> Result<ChatMessage, ChatError> {
    super::edit(store, requester, id, change, now).map(|edited| edited.message)
}

trait Setup: Store + UserWriter + ChannelWriter {}
impl<S: Store + UserWriter + ChannelWriter> Setup for S {}

fn create_user<S: Setup>(store: &mut S, key: u8, name: &str) -> UserRecord {
    store
        .create_user(
            &PublicKey::from_bytes([key; 32]),
            &Nickname::new(name).unwrap(),
            Timestamp(0),
        )
        .unwrap()
}

fn create_channel<S: Setup>(
    store: &mut S,
    name: &str,
    history: HistoryMode,
    audience: ChannelAudience,
) -> ChannelId {
    let draft = ChannelDraft {
        category_id: None,
        name: ChannelName::new(name).unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
        history,
        audience,
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
        files: disvoice_protocol::FilePolicy::default(),
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
    };
    store.insert_channel(&draft).unwrap()
}

/// Two users (alice, bob) and two public channels.
fn prepare<S: Setup>(store: &mut S) -> (UserId, UserId, ChannelId, ChannelId) {
    let (alice, bob) = (create_user(store, 1, "alice"), create_user(store, 2, "bob"));
    let public = |store: &mut S, name| {
        create_channel(
            store,
            name,
            HistoryMode::default(),
            ChannelAudience::Everyone,
        )
    };
    let (un, deux) = (public(store, "un"), public(store, "deux"));
    (alice.id, bob.id, un, deux)
}

/// `latest` or `before` page, as the V1.4 client requests them:
/// messages and state of the old side.
fn history<S: Store>(
    store: &S,
    viewer: Viewer,
    channel: ChannelId,
    before: Option<MessageId>,
) -> Result<(Vec<ChatMessage>, HistoryState), ChatError> {
    let anchor = HistoryAnchor::older_than(before);
    let page = crate::chat::history::history(store, reading(viewer), channel, anchor)?;
    Ok((page.messages, page.older))
}

/// Reader with no reaction or message: the history tests only look
/// at what they see.
fn reading(viewer: Viewer) -> Requester {
    Requester {
        user_id: UserId::new(u64::MAX >> 1).unwrap(),
        viewer,
        now: Timestamp(0),
    }
}

fn viewer(powers: Powers, floor: HistoryFloor) -> Viewer {
    Viewer::new(powers, floor)
}

fn member(user_id: UserId) -> Requester {
    Requester {
        user_id,
        viewer: viewer(Powers::member(), HistoryFloor::default()),
        now: Timestamp(0),
    }
}

fn admin(user_id: UserId) -> Requester {
    Requester {
        user_id,
        viewer: viewer(Powers::admin(), HistoryFloor::default()),
        now: Timestamp(0),
    }
}

/// Makes an admin of whoever has this key: a gesture on a message reads the
/// roles of both in the storage.
fn promote<S: Store>(store: &mut S, key: u8) {
    let key = PublicKey::from_bytes([key; 32]);
    store.add_admin_key(&key, Timestamp(0)).unwrap();
}

fn post<S: Store>(store: &mut S, author: Requester, channel: ChannelId, text: &str) -> ChatMessage {
    let draft = MessageDraft {
        channel_id: channel,
        author_id: author.user_id,
        body: Some(MessageBody::new(text).unwrap()),
        created_at: Timestamp(1_000),
        reply_to: None,
    };
    send(store, author.viewer, &draft, &MessageFiles::Nothing)
        .unwrap()
        .message
}

fn messages_are_signed_and_editable_by_their_author<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let sent = post(&mut store, member(alice), channel, "bonjour");
    assert_eq!(sent.author_nickname.as_str(), "alice");
    assert_eq!(sent.created_at, Timestamp(1_000));
    assert_eq!(sent.edited_at, None);
    let body = MessageBody::new("bonjour à tous").unwrap();
    let error = edit(
        &mut store,
        admin(bob),
        sent.id,
        &MessageChange::text(body.clone()),
        Timestamp(2_000),
    )
    .unwrap_err();
    assert!(matches!(error, ChatError::Forbidden(_)));
    let edited = edit(
        &mut store,
        member(alice),
        sent.id,
        &MessageChange::text(body.clone()),
        Timestamp(2_000),
    )
    .unwrap();
    assert_eq!(edited.content.as_text().unwrap().body(), Some(&body));
    assert_eq!(edited.edited_at, Some(Timestamp(2_000)));
    let draft = MessageDraft {
        channel_id: ChannelId::new(99).unwrap(),
        author_id: alice,
        body: Some(body),
        created_at: Timestamp(0),
        reply_to: None,
    };
    let unknown = send(
        &mut store,
        member(alice).viewer,
        &draft,
        &MessageFiles::Nothing,
    );
    assert!(matches!(unknown, Err(ChatError::NotFound)));
}

fn deletion_by_author_or_admin<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let first = post(&mut store, member(alice), channel, "un");
    let second = post(&mut store, member(alice), channel, "deux");
    let error = delete(&mut store, member(bob), first.id).unwrap_err();
    assert!(matches!(error, ChatError::Forbidden(_)));
    assert_eq!(
        delete(&mut store, member(alice), first.id).unwrap(),
        (channel, Holding::Nothing)
    );
    promote(&mut store, 2);
    let deleted = delete(&mut store, admin(bob), second.id).unwrap();
    assert_eq!(deleted, (channel, Holding::Nothing));
    let error = delete(&mut store, admin(bob), second.id).unwrap_err();
    assert!(matches!(error, ChatError::NotFound));
    // A deleted identifier is never reused.
    assert!(post(&mut store, member(alice), channel, "trois").id > second.id);
}

fn history_pages_go_backwards_by_fifty<S: Setup>(mut store: S) {
    let (alice, _, channel, other) = prepare(&mut store);
    post(&mut store, member(alice), other, "ailleurs");
    let sent: Vec<MessageId> = (0..120)
        .map(|i| post(&mut store, member(alice), channel, &format!("m{i}")).id)
        .collect();
    let reader = member(alice).viewer;
    let (first, state) = history(&store, reader, channel, None).unwrap();
    assert_eq!(state, HistoryState::More);
    assert_eq!(first.len(), 50);
    assert_eq!(first[0].id, sent[119]);
    let (second, state) = history(&store, reader, channel, Some(first[49].id)).unwrap();
    assert_eq!((second.len(), state), (50, HistoryState::More));
    assert_eq!(second[0].id, sent[69]);
    let (third, state) = history(&store, reader, channel, Some(second[49].id)).unwrap();
    assert_eq!((third.len(), state), (20, HistoryState::Complete));
    assert_eq!(third[19].id, sent[0]);
    let unknown = ChannelId::new(99).unwrap();
    assert!(matches!(
        history(&store, reader, unknown, None),
        Err(ChatError::NotFound)
    ));
}

fn unread_counts_follow_mark_read<S: Setup>(mut store: S) {
    let (alice, bob, channel, other) = prepare(&mut store);
    let ids: Vec<MessageId> = (0..3)
        .map(|i| post(&mut store, member(alice), channel, &format!("m{i}")).id)
        .collect();
    post(&mut store, member(bob), channel, "de bob");
    let elsewhere = post(&mut store, member(alice), other, "ailleurs").id;
    let count = |channel_id, count| UnreadCount {
        channel_id,
        count,
        mentions: 0,
        everyone_mentions: 0,
        replies: 0,
    };
    let none = HistoryFloor::default();
    assert_eq!(
        store.unread_counts(bob, none).unwrap(),
        [count(channel, 3), count(other, 1)]
    );
    assert!(store.unread_counts(alice, none).unwrap() == [count(channel, 1)]);
    mark_read(&mut store, member(bob), channel, ids[1]).unwrap();
    // Going backwards does not make unread counts reappear.
    mark_read(&mut store, member(bob), channel, ids[0]).unwrap();
    assert_eq!(
        store.unread_counts(bob, none).unwrap(),
        [count(channel, 1), count(other, 1)]
    );
    let error = mark_read(&mut store, member(bob), channel, elsewhere).unwrap_err();
    assert!(matches!(error, ChatError::NotFound));
    mark_read(&mut store, member(bob), other, elsewhere).unwrap();
    assert_eq!(store.unread_counts(bob, none).unwrap(), [count(channel, 1)]);
}

fn sqlite() -> SqliteStore {
    SqliteStore::open_in_memory().unwrap()
}

#[test]
fn messages_are_signed_and_editable_by_their_author_in_memory() {
    messages_are_signed_and_editable_by_their_author(MemoryStore::default());
}

#[test]
fn messages_are_signed_and_editable_by_their_author_in_sqlite() {
    messages_are_signed_and_editable_by_their_author(sqlite());
}

#[test]
fn deletion_by_author_or_admin_in_memory() {
    deletion_by_author_or_admin(MemoryStore::default());
}

#[test]
fn deletion_by_author_or_admin_in_sqlite() {
    deletion_by_author_or_admin(sqlite());
}

#[test]
fn history_pages_go_backwards_by_fifty_in_memory() {
    history_pages_go_backwards_by_fifty(MemoryStore::default());
}

#[test]
fn history_pages_go_backwards_by_fifty_in_sqlite() {
    history_pages_go_backwards_by_fifty(sqlite());
}

#[test]
fn unread_counts_follow_mark_read_in_memory() {
    unread_counts_follow_mark_read(MemoryStore::default());
}

#[test]
fn unread_counts_follow_mark_read_in_sqlite() {
    unread_counts_follow_mark_read(sqlite());
}
