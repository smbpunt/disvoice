//! Notes of the playbacks (F539, F540): never unread, read, quoted, pinned
//! and found like a message, never edited, deleted by their author or an
//! admin, gone with the retention. Same scenarios in memory and in SQLite.
//! Who may leave one: `playback::notes`.

use disvoice_protocol::{
    CleanupTarget, Emoji, EntryNote, ErrorCode, MessageContent, PinState, PlaybackCount,
    PlaybackMedia, PlaybackNote, PlaybackOutcome, PlaylistId, PlaylistNote, PreviewTitle,
    QuotedContent, Reply, Retention, SearchQuery, SearchScope, VideoId,
};

use super::*;
use crate::chat::SearchReader;
use crate::chat::pins::store::{pin, pins};
use crate::chat::reactions::store::add;
use crate::chat::search::store::search;
use crate::cleanup::{CleanupReader, preview};
use crate::playback::notes::{NoteDraft, NoteWriter};
use crate::profile::MemberStats;
use crate::server_info::LayoutStore;

trait Noting: Setup + NoteWriter + SearchReader + LayoutStore + CleanupReader + MemberStats {}
impl<S> Noting for S where
    S: Setup + NoteWriter + SearchReader + LayoutStore + CleanupReader + MemberStats
{
}

fn note(title: &str) -> PlaybackNote {
    PlaybackNote::Entry(EntryNote {
        media: PlaybackMedia::Video,
        video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
        title: PreviewTitle::new(title).unwrap(),
        outcome: PlaybackOutcome::Launched,
    })
}

fn leave<S: Noting>(store: &mut S, author: UserId, channel: ChannelId, title: &str) -> MessageId {
    insert(store, author, channel, note(title))
}

fn insert<S: Noting>(
    store: &mut S,
    author_id: UserId,
    channel_id: ChannelId,
    note: PlaybackNote,
) -> MessageId {
    let draft = NoteDraft {
        channel_id,
        author_id,
        note,
        created_at: Timestamp(1_500),
    };
    store.insert_note(&draft).unwrap()
}

fn reply<S: Store>(store: &mut S, author: UserId, channel: ChannelId, to: MessageId) -> MessageId {
    let draft = MessageDraft {
        channel_id: channel,
        author_id: author,
        body: Some(MessageBody::new("réponse").unwrap()),
        created_at: Timestamp(2_000),
        reply_to: Some(to),
    };
    let sent = send(store, member(author).viewer, &draft, &MessageFiles::Nothing);
    sent.unwrap().message.id
}

/// Unread of `user`, all channels together: (messages, replies).
fn unread<S: Store>(store: &S, user: UserId) -> (u64, u64) {
    let counts = store.unread_counts(user, HistoryFloor::default()).unwrap();
    counts.iter().fold((0, 0), |(count, replies), channel| {
        assert_eq!((channel.mentions, channel.everyone_mentions), (0, 0));
        (count + channel.count, replies + channel.replies)
    })
}

/// F540: a note counts for nobody, alone, among unread messages, or last of
/// the channel; the reading stays right on both sides of it.
fn notes_are_never_unread<S: Noting>(mut store: S) {
    let (alice, bob, channel, other) = prepare(&mut store);
    leave(&mut store, alice, other, "@bob et @tous");
    assert_eq!(
        store.unread_counts(bob, HistoryFloor::default()).unwrap(),
        []
    );
    let first = post(&mut store, member(alice), channel, "un").id;
    let middle = leave(&mut store, alice, channel, "au milieu");
    post(&mut store, member(alice), channel, "deux");
    let last = leave(&mut store, alice, channel, "en dernier");
    assert_eq!(unread(&store, bob), (2, 0));
    mark_read(&mut store, member(bob), channel, first).unwrap();
    assert_eq!(unread(&store, bob), (1, 0));
    mark_read(&mut store, member(bob), channel, middle).unwrap();
    assert_eq!(unread(&store, bob), (1, 0));
    mark_read(&mut store, member(bob), channel, last).unwrap();
    assert_eq!(store.last_read(bob, channel).unwrap(), Some(last));
    assert_eq!(unread(&store, bob), (0, 0));
    // What people write after a note counts, an answer to it included.
    reply(&mut store, bob, channel, last);
    assert_eq!(unread(&store, alice), (1, 1));
    post(&mut store, member(alice), channel, "trois");
    assert_eq!(unread(&store, bob), (1, 0));
}

/// F539, F540: a note is read everywhere a message is.
fn notes_are_read_like_messages<S: Noting>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let id = leave(&mut store, alice, channel, "Rick Astley - Never Gonna");
    let answer = reply(&mut store, bob, channel, id);
    let (page, _) = history(&store, member(bob).viewer, channel, None).unwrap();
    let [quoting, read] = &page[..] else {
        panic!("two messages: {page:?}")
    };
    assert_eq!((quoting.id, read.id), (answer, id));
    let content = MessageContent::Playback(note("Rick Astley - Never Gonna"));
    assert_eq!(read.content, content);
    assert_eq!((read.author_id, read.edited_at), (alice, None));
    assert_eq!((&read.mentions, &read.reply), (&MentionSet::none(), &None));
    let quoted = Reply::Available {
        message_id: id,
        author_id: alice,
        author_nickname: Nickname::new("alice").unwrap(),
        content: QuotedContent::of(&content),
    };
    assert_eq!(quoting.reply, Some(quoted));

    let thumbs = Emoji::new("👍").unwrap();
    add(&mut store, member(bob), id, thumbs).unwrap();
    assert_eq!(store.reactions_of(id).unwrap().len(), 1);
    pin(&mut store, admin(bob), id).unwrap();
    let pinned = pins(&store, member(bob), channel, None).unwrap().messages;
    assert_eq!(pinned[0].content, content);
    assert_eq!(pinned[0].pin, PinState::Pinned);
    let found = |words: &str| found(&store, bob, words);
    assert_eq!(found("never astl"), [id]);
    // Its title only: neither its video, nor what it is.
    for elsewhere in ["dQw4w9WgXcQ", "video", "launched"] {
        assert_eq!(found(elsewhere), [], "{elsewhere}");
    }
    // What a member wrote, not what they launched (F307).
    assert_eq!(store.message_count(alice).unwrap().get(), 0);
    assert_eq!(store.message_count(bob).unwrap().get(), 1);
}

/// What this member finds with these words, everywhere.
fn found<S: Noting>(store: &S, who: UserId, words: &str) -> Vec<MessageId> {
    let query = SearchQuery::new(words).unwrap();
    let page = search(store, member(who), SearchScope::Server, &query, None).unwrap();
    page.messages.iter().map(|message| message.id).collect()
}

/// F539: whatever was launched and whatever became of it is read back as it
/// was written.
fn every_note_is_read_back<S: Noting>(mut store: S) {
    use PlaybackOutcome::{Blocked, Failed, Launched, Live};
    let (alice, _, channel, _) = prepare(&mut store);
    for media in [PlaybackMedia::Music, PlaybackMedia::Video] {
        for outcome in [Launched, Blocked, Live, Failed] {
            let note = PlaybackNote::Entry(EntryNote {
                media,
                video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
                title: PreviewTitle::new("Un titre").unwrap(),
                outcome,
            });
            let id = insert(&mut store, alice, channel, note.clone());
            let read = store.message(id).unwrap().unwrap();
            assert_eq!(read.content, MessageContent::Playback(note));
        }
    }
}

fn playlist(title: Option<&str>) -> PlaybackNote {
    PlaybackNote::Playlist(PlaylistNote {
        media: PlaybackMedia::Music,
        playlist_id: PlaylistId::new("PLqW3eRtY").unwrap(),
        title: title.map(|title| PreviewTitle::new(title).unwrap()),
        added: PlaybackCount::new(100).unwrap(),
    })
}

/// F540, F563: the note of a playlist is read back as it was written, its name
/// known or not, quoted by an answer, and found by its name only.
fn a_playlist_has_its_note<S: Noting>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let mut named = None;
    for title in [None, Some("Les plus belles chansons")] {
        let note = playlist(title);
        let id = insert(&mut store, alice, channel, note.clone());
        let read = store.message(id).unwrap().unwrap();
        assert_eq!(read.content, MessageContent::Playback(note.clone()));
        let answer = reply(&mut store, bob, channel, id);
        let answer = store.message(answer).unwrap().unwrap();
        let Some(Reply::Available { content, .. }) = answer.reply else {
            panic!("quote expected");
        };
        assert_eq!(content, QuotedContent::Playback(note));
        named = Some(id);
    }
    let found = |words: &str| found(&store, bob, words);
    assert_eq!(found("belles chansons"), Vec::from_iter(named));
    assert_eq!(found("PLqW3eRtY"), []);
}

/// F540: nobody edits a note, its author neither, and a refused edit
/// changes nothing.
fn notes_are_never_edited<S: Noting>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let id = leave(&mut store, alice, channel, "Un titre");
    let before = store.message(id).unwrap();
    let with_text = MessageChange::text(MessageBody::new("autre chose").unwrap());
    let without = MessageChange {
        body: None,
        remove: Vec::new(),
    };
    for change in [&with_text, &without] {
        for (who, code) in [
            (member(alice), ErrorCode::InvalidState),
            (admin(alice), ErrorCode::InvalidState),
            (member(bob), ErrorCode::Forbidden),
            (admin(bob), ErrorCode::Forbidden),
        ] {
            let refused = edit(&mut store, who, id, change, Timestamp(9));
            assert_eq!(refused.map_err(ErrorCode::from), Err(code));
        }
    }
    assert_eq!(store.message(id).unwrap(), before);
}

/// F540: deleted like a message of the person who launched; the answers no
/// longer quote it, and nothing finds it.
fn notes_are_deleted_by_their_author_or_an_admin<S: Noting>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let own = leave(&mut store, alice, channel, "Un titre");
    let moderated = leave(&mut store, alice, channel, "Un autre titre");
    let answer = reply(&mut store, bob, channel, own);
    let refused = delete(&mut store, member(bob), own);
    assert!(matches!(refused, Err(ChatError::Forbidden(_))));
    let gone = (channel, Holding::Nothing);
    assert_eq!(delete(&mut store, member(alice), own).unwrap(), gone);
    promote(&mut store, 2);
    assert_eq!(delete(&mut store, admin(bob), moderated).unwrap(), gone);
    let (page, _) = history(&store, member(bob).viewer, channel, None).unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(
        (page[0].id, &page[0].reply),
        (answer, &Some(Reply::Unavailable))
    );
    let query = SearchQuery::new("titre").unwrap();
    let found = search(&store, member(bob), SearchScope::Server, &query, None).unwrap();
    assert_eq!(found.messages, []);
}

/// F258, F540: the messages of a channel kept 7 days, its notes too; the
/// files alone kept 7 days, they stay, having neither text nor file.
fn notes_follow_the_retention<S: Noting>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let old = leave(&mut store, alice, channel, "Un titre");
    let pinned = leave(&mut store, alice, channel, "Un titre épinglé");
    pin(&mut store, admin(bob), pinned).unwrap();
    let now = Timestamp(8 * 24 * 60 * 60 * 1_000);
    let leaving = |keep_files, keep_messages| {
        let target = CleanupTarget::Retention {
            channel_id: channel,
            keep_files,
            keep_messages,
        };
        let selection = preview(&store, target, now).unwrap();
        assert_eq!(selection.stripped, []);
        selection.deleted
    };
    let (week, forever) = (Retention::Days7, Retention::Forever);
    assert_eq!(leaving(week, forever), []);
    assert_eq!(leaving(forever, week), [(channel, old)]);
}

#[test]
fn notes_are_never_unread_in_memory() {
    notes_are_never_unread(MemoryStore::default());
}

#[test]
fn notes_are_never_unread_in_sqlite() {
    notes_are_never_unread(sqlite());
}

#[test]
fn notes_are_read_like_messages_in_memory() {
    notes_are_read_like_messages(MemoryStore::default());
}

#[test]
fn notes_are_read_like_messages_in_sqlite() {
    notes_are_read_like_messages(sqlite());
}

#[test]
fn every_note_is_read_back_in_memory() {
    every_note_is_read_back(MemoryStore::default());
}

#[test]
fn every_note_is_read_back_in_sqlite() {
    every_note_is_read_back(sqlite());
}

#[test]
fn a_playlist_has_its_note_in_memory() {
    a_playlist_has_its_note(MemoryStore::default());
}

#[test]
fn a_playlist_has_its_note_in_sqlite() {
    a_playlist_has_its_note(sqlite());
}

#[test]
fn notes_are_never_edited_in_memory() {
    notes_are_never_edited(MemoryStore::default());
}

#[test]
fn notes_are_never_edited_in_sqlite() {
    notes_are_never_edited(sqlite());
}

#[test]
fn notes_are_deleted_by_their_author_or_an_admin_in_memory() {
    notes_are_deleted_by_their_author_or_an_admin(MemoryStore::default());
}

#[test]
fn notes_are_deleted_by_their_author_or_an_admin_in_sqlite() {
    notes_are_deleted_by_their_author_or_an_admin(sqlite());
}

#[test]
fn notes_follow_the_retention_in_memory() {
    notes_follow_the_retention(MemoryStore::default());
}

#[test]
fn notes_follow_the_retention_in_sqlite() {
    notes_follow_the_retention(sqlite());
}
