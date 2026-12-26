//! Tools for the tests of the notes left in the chat by the music and the
//! videos (F539, F540): a real server, a note left as an entry of a member
//! does, and the requests of the chat that meet it.

#![allow(dead_code)]

use std::path::Path;

use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, ErrorCode, MessageBody, MessageContent, MessageId,
    OutgoingContent, PlaybackMedia, PlaybackNote, PlaybackOutcome, PreviewTitle, SearchQuery,
    SearchScope, ServerMessage, UnreadCount, UserId, VideoId,
};

use crate::common::Client;
use crate::files_common::Session;
use crate::preview_common::Previews;

/// Voice channel where the entries play: its name is never told by a note.
pub const VOICE: &str = "[[channels]]\nname = \"salon-vocal\"\ntype = \"voice\"";

/// A video that played.
pub fn note(title: &str) -> PlaybackNote {
    PlaybackNote {
        media: PlaybackMedia::Video,
        video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
        title: PreviewTitle::new(title).unwrap(),
        outcome: PlaybackOutcome::Played,
    }
}

/// A server, its admin "root" and two members, the author of the notes and
/// a reader.
pub struct Bench {
    pub previews: Previews,
    pub admin: Session,
    pub alice_client: Client,
    pub alice: Session,
    pub bob_client: Client,
    pub bob: Session,
    pub general: ChannelId,
}

impl Bench {
    pub async fn start() -> Self {
        let previews = Previews::start(VOICE).await;
        let address = previews.server.local_addr();
        let admin = previews.admin_session().await;
        let (alice_client, bob_client) = (Client::new(), Client::new());
        let alice = Session::open(address, &alice_client, "alice").await;
        let bob = Session::open(address, &bob_client, "bob").await;
        let general = admin.channel("général");
        Self {
            previews,
            admin,
            alice_client,
            alice,
            bob_client,
            bob,
            general,
        }
    }

    /// Leaves `note` in `channel`, as an entry of `requester` does.
    pub async fn leave(&self, requester: UserId, channel: ChannelId, note: PlaybackNote) {
        let server = &self.previews.server;
        server.leave_playback_note(requester, channel, note).await;
    }

    /// A note of alice in "général", as the admin receives it.
    pub async fn note_of_alice(&mut self, title: &str) -> ChatMessage {
        self.leave(self.alice.user_id, self.general, note(title))
            .await;
        next_note(&mut self.admin).await
    }

    /// Unread counts of bob, connected again.
    pub async fn unread_of_bob(&mut self) -> Vec<UnreadCount> {
        let address = self.previews.server.local_addr();
        self.bob = Session::open(address, &self.bob_client, "bob").await;
        self.bob.server.unread.clone()
    }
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
