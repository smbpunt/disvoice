//! Tools for the tests of the notes left in the chat by the music and the
//! videos (F539, F540): a real server, videos launched by a member from a
//! text channel and played, and the requests of the chat that meet their
//! notes.

#![allow(dead_code)]

use std::path::Path;

use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, EntryNote, ErrorCode, MessageBody, MessageContent,
    MessageId, OutgoingContent, PlaybackAction, PlaybackEntry, PlaybackEntryId, PlaybackEvent,
    PlaybackMedia, PlaybackNote, PlaybackOutcome, PlaybackQueueChange, PlaybackTarget,
    PreviewTitle, SearchQuery, SearchScope, ServerMessage, UnreadCount, VideoId,
};

use crate::common::Client;
use crate::files_common::Session;
use crate::play_common::{control, join, launch, playback_events, plays, video, watch};
use crate::preview_common::Previews;
use crate::youtube_common::{oembed_path, open_on, titled};

/// Voice channel where the entries play: its name is never told by a note.
pub const VOICE: &str = "[[channels]]\nname = \"salon-vocal\"\ntype = \"voice\"";

/// The only video of these tests; its title changes from one launch to the
/// next.
pub fn video_id() -> VideoId {
    VideoId::new("dQw4w9WgXcQ").unwrap()
}

/// A video whose turn came.
pub fn note(title: &str) -> PlaybackNote {
    PlaybackNote::Entry(EntryNote {
        media: PlaybackMedia::Video,
        video_id: video_id(),
        title: PreviewTitle::new(title).unwrap(),
        outcome: PlaybackOutcome::Launched,
    })
}

/// A server, its admin "root" and two members: alice, in the voice channel,
/// author of the notes, and a reader.
pub struct Bench {
    pub previews: Previews,
    pub admin: Session,
    pub alice_client: Client,
    pub alice: Session,
    pub bob_client: Client,
    pub bob: Session,
    pub general: ChannelId,
    pub voice: ChannelId,
}

impl Bench {
    pub async fn start() -> Self {
        let previews = Previews::start(VOICE).await;
        open_on(&previews.world);
        let address = previews.server.local_addr();
        let admin = previews.admin_session().await;
        let (alice_client, bob_client) = (Client::new(), Client::new());
        let mut alice = Session::open(address, &alice_client, "alice").await;
        let bob = Session::open(address, &bob_client, "bob").await;
        let general = admin.channel("général");
        let voice = admin.channel("salon-vocal");
        join(&mut alice, voice).await.unwrap();
        Self {
            previews,
            admin,
            alice_client,
            alice,
            bob_client,
            bob,
            general,
            voice,
        }
    }

    /// Alice launches a video of this title from `channel`; its entry, that
    /// nobody watches yet.
    pub async fn launch(&mut self, channel: ChannelId, title: &str) -> PlaybackEntryId {
        let video_id = video_id();
        let site = &self.previews.world.site;
        site.route(&oembed_path(&video_id), titled(title));
        let request = video(channel, PlaybackTarget::Video { video_id });
        let (launched, told) = launch(&mut self.alice, request).await;
        launched.unwrap();
        let entries = playback_events(&told).into_iter().flat_map(entries);
        let mut named = entries.filter(|entry| entry.title.as_str() == title);
        named.next().expect("the entry launched").entry_id
    }

    /// Alice launches a video from `channel`, which plays, then passes it.
    pub async fn leave(&mut self, channel: ChannelId, title: &str) {
        let entry = self.launch(channel, title).await;
        play(&mut self.alice, entry).await;
        skip(&mut self.alice, entry).await;
    }

    /// A note of alice in "général", as the admin receives it.
    pub async fn note_of_alice(&mut self, title: &str) -> ChatMessage {
        self.leave(self.general, title).await;
        next_note(&mut self.admin).await
    }

    /// Unread counts of bob, connected again.
    pub async fn unread_of_bob(&mut self) -> Vec<UnreadCount> {
        let address = self.previews.server.local_addr();
        self.bob = Session::open(address, &self.bob_client, "bob").await;
        self.bob.server.unread.clone()
    }
}

/// Entries told by this event, the current one first.
fn entries(event: &PlaybackEvent) -> Vec<&PlaybackEntry> {
    match event {
        PlaybackEvent::PlaybackChanged { current, .. } => {
            current.iter().map(|current| &current.entry).collect()
        }
        PlaybackEvent::PlaybackQueueChanged { change, .. } => match change {
            PlaybackQueueChange::Replaced { entries } | PlaybackQueueChange::Added { entries } => {
                entries.as_slice().iter().collect()
            }
            PlaybackQueueChange::Removed { .. }
            | PlaybackQueueChange::Moved { .. }
            | PlaybackQueueChange::Unknown => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// `session` watches this entry, which plays.
pub async fn play(session: &mut Session, entry: PlaybackEntryId) {
    watch(session, entry).await.unwrap();
    plays(session, entry, 600, 0).await.unwrap();
}

/// Passes this entry.
pub async fn skip(session: &mut Session, entry: PlaybackEntryId) {
    let skipped = control(session, entry, PlaybackAction::Skip).await;
    skipped.unwrap();
}

/// Title and outcome of the note of an entry.
pub fn left(note: &PlaybackNote) -> (&str, PlaybackOutcome) {
    match note {
        PlaybackNote::Entry(entry) => (entry.title.as_str(), entry.outcome),
        PlaybackNote::Playlist(_) => panic!("note of an entry expected: {note:?}"),
    }
}

/// What is written in the chat of an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrote {
    /// A new message: its title, and what became of it.
    Left(String, PlaybackOutcome),
    /// The same, in a message already there.
    Corrected(String, PlaybackOutcome),
}

/// Next note, or correction of one, received by `session`; its message.
pub async fn next_wrote(session: &mut Session) -> (Wrote, ChatMessage) {
    let written = |message: &ServerMessage| match message {
        ServerMessage::MessageCreated { message } | ServerMessage::MessageEdited { message } => {
            matches!(message.content, MessageContent::Playback(_))
        }
        _ => false,
    };
    let (message, wrote): (_, fn(_, _) -> _) = match session.wait_for(written).await {
        ServerMessage::MessageCreated { message } => (message, Wrote::Left),
        ServerMessage::MessageEdited { message } => (message, Wrote::Corrected),
        other => unreachable!("{other:?}"),
    };
    let MessageContent::Playback(note) = &message.content else {
        unreachable!()
    };
    let (title, outcome) = left(note);
    (wrote(title.to_owned(), outcome), message)
}

/// Is it the creation of a note?
pub fn is_note(message: &ServerMessage) -> bool {
    matches!(message, ServerMessage::MessageCreated { message }
        if matches!(message.content, MessageContent::Playback(_)))
}

/// Next note received by `session`.
pub async fn next_note(session: &mut Session) -> ChatMessage {
    match session.wait_for(is_note).await {
        ServerMessage::MessageCreated { message } => message,
        other => unreachable!("{other:?}"),
    }
}

/// `count` messages unread in `channel_id`, `replies` of them replies.
pub fn unread(channel_id: ChannelId, count: u64, replies: u64) -> UnreadCount {
    UnreadCount {
        channel_id,
        count,
        mentions: 0,
        everyone_mentions: 0,
        replies,
    }
}

/// `delete_message`.
pub async fn delete(session: &mut Session, message_id: MessageId) -> Result<(), ErrorCode> {
    let request = ClientMessage::DeleteMessage { message_id };
    session.ask(request).await.0
}

/// Replies to `target`; the message as `session` receives it.
pub async fn reply(session: &mut Session, target: &ChatMessage, text: &str) -> ChatMessage {
    let request = ClientMessage::SendMessage {
        channel_id: target.channel_id,
        content: OutgoingContent::text(MessageBody::new(text).unwrap()),
        reply_to: Some(target.id),
    };
    session.ask(request).await.0.unwrap();
    let created = session
        .wait_for(
            |m| matches!(m, ServerMessage::MessageCreated { message } if message.reply.is_some()),
        )
        .await;
    match created {
        ServerMessage::MessageCreated { message } => message,
        other => unreachable!("{other:?}"),
    }
}

/// Messages found on the whole server by `text`.
pub async fn search(session: &mut Session, text: &str) -> Vec<ChatMessage> {
    let request = ClientMessage::SearchMessages {
        scope: SearchScope::Server,
        query: SearchQuery::new(text).unwrap(),
        before: None,
    };
    let is_page = |m: &ServerMessage| matches!(m, ServerMessage::SearchResults { .. });
    let (answer, before) = session.ask(request).await;
    answer.unwrap();
    let page = match before.into_iter().find(is_page) {
        Some(page) => page,
        None => session.wait_for(is_page).await,
    };
    match page {
        ServerMessage::SearchResults { messages, .. } => messages,
        other => unreachable!("{other:?}"),
    }
}

/// Rows left of the notes, and of the words indexed, in the database of a
/// stopped server.
pub fn rows_left(data: &Path) -> (i64, i64) {
    let connection = rusqlite::Connection::open(data.join("disvoice.sqlite")).unwrap();
    let count = |table: &str| {
        let sql = format!("SELECT COUNT(*) FROM {table}");
        connection.query_row(&sql, [], |row| row.get(0)).unwrap()
    };
    (count("playback_notes"), count("message_words"))
}
