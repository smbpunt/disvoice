//! Tools for the reaction and pinned message tests: requests, expected
//! events and raw history page, reactions included.

#![allow(dead_code)]

use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, Emoji, History, HistoryAnchor, MessageId,
    MessageReaction, ReactionChange, ReactionCount, Reactor, ServerMessage, UserId,
};

use crate::support::wait_for;

/// Test channels: two text channels open to everyone, in "since
/// arrival" (default value), another with full history, and a
/// channel reserved to admins.
pub const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
     [[channels]]\nname = \"autre\"\ntype = \"text\"\n\
     [[channels]]\nname = \"complet\"\ntype = \"text\"\nhistory = \"full\"\n\
     [[channels]]\nname = \"secret\"\ntype = \"text\"\naudience = \"admins\"\n";

/// Emoji of the table.
pub fn emoji(text: &str) -> Emoji {
    Emoji::new(text).unwrap()
}

/// `add_reaction`.
pub fn react(message_id: MessageId, text: &str) -> ClientMessage {
    ClientMessage::AddReaction {
        message_id,
        emoji: emoji(text),
    }
}

/// `remove_reaction`.
pub fn unreact(message_id: MessageId, text: &str) -> ClientMessage {
    ClientMessage::RemoveReaction {
        message_id,
        emoji: emoji(text),
    }
}

/// Expected `reaction_changed`.
pub fn changed(
    message: &ChatMessage,
    text: &str,
    user_id: UserId,
    change: ReactionChange,
    count: u32,
) -> ServerMessage {
    ServerMessage::ReactionChanged {
        channel_id: message.channel_id,
        message_id: message.id,
        emoji: emoji(text),
        user_id,
        change,
        count: ReactionCount(count),
    }
}

/// Next `reaction_changed` received by this session.
pub async fn next_change(connection: &mut Connection) -> ServerMessage {
    wait_for(connection, |message| {
        matches!(message, ServerMessage::ReactionChanged { .. })
    })
    .await
}

/// Most recent history page as the server sends it:
/// messages (from newest to oldest) and reactions.
pub async fn latest_page(
    connection: &mut Connection,
    channel_id: ChannelId,
) -> (Vec<ChatMessage>, Vec<MessageReaction>) {
    let anchor = HistoryAnchor::Latest;
    let request = ClientMessage::FetchHistory { channel_id, anchor };
    connection.send(request).await.unwrap();
    let page = wait_for(connection, |message| {
        matches!(message, ServerMessage::History(History { channel_id: id, .. }) if *id == channel_id)
    })
    .await;
    match page {
        ServerMessage::History(History {
            messages,
            reactions,
            ..
        }) => (messages, reactions),
        other => unreachable!("{other:?}"),
    }
}

/// Badges of a message in the page: (emoji, count, "I reacted").
pub fn badges(
    reactions: &[MessageReaction],
    id: MessageId,
) -> Vec<(String, u32, disvoice_protocol::OwnReaction)> {
    reactions
        .iter()
        .filter(|reaction| reaction.message_id == id)
        .map(|reaction| {
            (
                reaction.emoji.as_str().to_owned(),
                reaction.count.0,
                reaction.own,
            )
        })
        .collect()
}

/// Response to `fetch_reactors`: the people and the total.
pub async fn reactors(
    connection: &mut Connection,
    message_id: MessageId,
    text: &str,
) -> (Vec<Reactor>, u32) {
    let request = ClientMessage::FetchReactors {
        message_id,
        emoji: emoji(text),
    };
    connection.send(request).await.unwrap();
    let answer = wait_for(connection, |message| {
        matches!(message, ServerMessage::Reactors { message_id: id, .. } if *id == message_id)
    })
    .await;
    match answer {
        ServerMessage::Reactors { users, total, .. } => (users, total.0),
        other => unreachable!("{other:?}"),
    }
}
