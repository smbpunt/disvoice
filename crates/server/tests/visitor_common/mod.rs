//! Tools for the tests of a visitor (F602, F603): what each message of the
//! server says of somebody, and a session whose every message is kept.

#![allow(dead_code)]

mod said;

use std::collections::{BTreeMap, BTreeSet};

use disvoice_protocol::{
    ChannelId, ClientMessage, DirectRequest, Emoji, ErrorCode, HistoryAnchor, MemberQuery,
    MessageBody, MessageId, OutgoingContent, ProfileRequest, SearchQuery, SearchScope,
    ServerMessage, ServerMute, UserId,
};

use crate::common::roles::{MEMBER, grant, hide_members};
use crate::files_common::Session;
use crate::members_common::heard;

pub use said::{Facet, said_in};

/// What a reader learnt of each person.
pub type Learnt = BTreeMap<UserId, BTreeSet<Facet>>;

/// A session, and everything it was told since it opened.
pub struct Watched {
    pub session: Session,
    pub told: Vec<ServerMessage>,
}

impl Watched {
    /// Watches a session that was just opened: its state counts.
    pub fn new(session: Session) -> Self {
        let server = Box::new(session.server.clone());
        let told = vec![ServerMessage::ViewRefreshed { server: *server }];
        Self { session, told }
    }

    pub fn id(&self) -> UserId {
        self.session.user_id
    }

    /// Asks for this, keeps what comes before the answer.
    pub async fn ask(&mut self, request: ClientMessage) -> Result<(), ErrorCode> {
        let (answer, before) = self.session.ask(request).await;
        self.told.extend(before);
        answer
    }

    /// Keeps all that was told until now; what is new.
    pub async fn listen(&mut self) -> Vec<ServerMessage> {
        let told = heard(&mut self.session).await;
        self.told.extend(told.iter().cloned());
        told
    }

    /// What all that was told says of the others.
    pub fn learnt(&self) -> Learnt {
        learnt(&self.told)
    }

    /// Was the number of members told?
    pub fn counts_members(&self) -> bool {
        self.told.iter().any(|m| said_in(m).counts_members)
    }
}

/// What these messages say of each person.
pub fn learnt(messages: &[ServerMessage]) -> Learnt {
    let mut learnt = Learnt::new();
    for message in messages {
        for (user, facet) in said_in(message).of {
            learnt.entry(user).or_default().insert(facet);
        }
    }
    learnt
}

/// Names, in JSON, of the kinds of messages received.
pub fn kinds(messages: &[ServerMessage]) -> BTreeSet<String> {
    let kind = |message: &ServerMessage| {
        let json = serde_json::to_value(message).unwrap();
        json["type"].as_str().unwrap().to_owned()
    };
    messages.iter().map(kind).collect()
}

/// Gives the role « Membre », which sees the members.
pub fn as_member(user_id: UserId) -> ClientMessage {
    grant(user_id, MEMBER)
}

/// From now on, whoever has no role is a visitor.
pub async fn close_the_list(admin: &mut Session) {
    does(admin, hide_members()).await;
}

/// This session asks for this, which is accepted.
pub async fn does(session: &mut Session, request: ClientMessage) {
    let answer = session.ask(request.clone()).await.0;
    assert_eq!(answer, Ok(()), "{request:?}");
}

/// Writes this in this place.
pub fn write(channel_id: ChannelId, text: &str) -> ClientMessage {
    ClientMessage::SendMessage {
        channel_id,
        content: OutgoingContent::text(MessageBody::new(text).unwrap()),
        reply_to: None,
    }
}

pub fn thumb() -> Emoji {
    Emoji::new("👍").unwrap()
}

pub fn react(message_id: MessageId) -> ClientMessage {
    let emoji = thumb();
    ClientMessage::AddReaction { message_id, emoji }
}

pub fn unreact(message_id: MessageId) -> ClientMessage {
    let emoji = thumb();
    ClientMessage::RemoveReaction { message_id, emoji }
}

pub fn reactors(message_id: MessageId) -> ClientMessage {
    let emoji = thumb();
    ClientMessage::FetchReactors { message_id, emoji }
}

pub fn mute(user_id: UserId, state: ServerMute) -> ClientMessage {
    ClientMessage::ServerMute { user_id, state }
}

/// Reads this place: its messages, its pins, and what a word finds there.
pub fn reading(channel_id: ChannelId, word: &str) -> [ClientMessage; 3] {
    [
        ClientMessage::FetchHistory {
            channel_id,
            anchor: HistoryAnchor::Latest,
        },
        ClientMessage::FetchPins {
            channel_id,
            before: None,
        },
        ClientMessage::SearchMessages {
            scope: SearchScope::Channel { channel_id },
            query: SearchQuery::new(word).unwrap(),
            before: None,
        },
    ]
}

pub fn card(user_id: UserId) -> ClientMessage {
    ClientMessage::Profile(ProfileRequest::FetchProfile { user_id })
}

pub fn direct(request: DirectRequest) -> ClientMessage {
    ClientMessage::Direct(request)
}

pub fn search_members(text: &str) -> ClientMessage {
    let query = MemberQuery::new(text).unwrap();
    direct(DirectRequest::SearchMembers { query })
}
