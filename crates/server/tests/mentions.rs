//! Mentions on a real server (F112, F114, F116): mention received with the
//! message, mention counter of an absent user at their connection, recomputation on
//! edit, reserved channel, `@tous`, and nothing in code (F198).

mod common;
mod policy_common;
mod support;

use common::settings::{Whom, allow};
use common::{Client, config_with_admin, start_server};
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelAction, ChannelId, ChatMessage, MentionSet, MentionedUsers, MessageId, ServerMessage,
    UnreadCount, UserId,
};
use policy_common::{body, channel_named, collect_until, created_text, post};

const CHANNELS: &str = "[[channels]]\nname = \"general\"\ntype = \"text\"\n\
                        [[channels]]\nname = \"admins\"\ntype = \"text\"\n";

fn users(ids: &[UserId]) -> MentionSet {
    MentionSet::Users {
        users: MentionedUsers::new(ids.to_vec()).unwrap(),
    }
}

/// Unread counts of a channel announced at connection: (messages, `@nickname`
/// mentions, `@tous` mentions).
fn unread_of(connection: &Connection, channel: ChannelId) -> (u64, u64, u64) {
    connection
        .welcome()
        .server
        .unread
        .iter()
        .find(|count| count.channel_id == channel)
        .map_or(
            (0, 0, 0),
            |UnreadCount {
                 count,
                 mentions,
                 everyone_mentions,
                 ..
             }| (*count, *mentions, *everyone_mentions),
        )
}

/// F112, F116: the mention arrives with the message; an absent user finds it
/// on their return; an edit recomputes it.
#[tokio::test]
async fn mentions_reach_their_target_now_or_later_and_follow_edits() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let carol_client = Client::new();
    let carol = carol_client
        .connect(address, "Carol M", None)
        .await
        .unwrap();
    let carol_id = carol.welcome().user_id;
    carol.close().await.unwrap();
    let mut bob = Client::new().connect(address, "bob", None).await.unwrap();
    let bob_id = bob.welcome().user_id;
    let general = channel_named(&alice, "general");

    let sent = post(&mut alice, general, "@bob et @carol m, à ce soir").await;
    assert_eq!(sent.mentions, users(&[bob_id, carol_id]));
    let received = collect_until(&mut bob, created_text("@bob et @carol m, à ce soir")).await;
    assert!(
        matches!(received.last(), Some(ServerMessage::MessageCreated { message })
        if message.mentions == users(&[bob_id, carol_id]))
    );

    let carol = carol_client
        .connect(address, "Carol M", None)
        .await
        .unwrap();
    assert_eq!(unread_of(&carol, general), (1, 1, 0));
    carol.close().await.unwrap();

    alice
        .edit_message(sent.id, body("finalement, seulement @bob"))
        .await
        .unwrap();
    let edited = collect_until(&mut bob, |message| {
        matches!(message, ServerMessage::MessageEdited { .. })
    })
    .await;
    assert!(
        matches!(edited.last(), Some(ServerMessage::MessageEdited { message })
        if message.mentions == users(&[bob_id]))
    );
    let carol = carol_client
        .connect(address, "Carol M", None)
        .await
        .unwrap();
    assert_eq!(unread_of(&carol, general), (1, 0, 0));
}

/// F114, F116: `@tous` from an admin mentions each reader, from a member
/// nobody; a member is not mentioned in a reserved channel, which they
/// do not read.
#[tokio::test]
async fn everyone_is_for_admins_and_reserved_channels_mention_only_readers() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let (general, reserved) = (
        channel_named(&chief, "general"),
        channel_named(&chief, "admins"),
    );
    chief
        .set_channel_setting(reserved, allow(ChannelAction::View, Whom::Admins))
        .await
        .unwrap();
    let bob_client = Client::new();
    let mut bob = bob_client.connect(address, "bob", None).await.unwrap();

    let loud = post(&mut chief, general, "@tous réunion à 18 h").await;
    assert_eq!(loud.mentions, MentionSet::Everyone);
    let plain = post(&mut bob, general, "@tous qui vient ?").await;
    assert_eq!(plain.mentions, MentionSet::none());
    let hidden = post(&mut chief, reserved, "@bob ne doit pas le savoir").await;
    assert_eq!(hidden.mentions, MentionSet::none());

    bob.close().await.unwrap();
    let bob = bob_client.connect(address, "bob", None).await.unwrap();
    assert_eq!(unread_of(&bob, general), (1, 0, 1), "the chief's @tous");
    assert_eq!(unread_of(&bob, reserved), (0, 0, 0));
}

/// A formatted channel and a plain-text channel (F199).
const FORMATTED_AND_RAW: &str = "[[channels]]\nname = \"general\"\ntype = \"text\"\n\
                                 [[channels]]\nname = \"brut\"\ntype = \"text\"\n\
                                 formatting = \"disabled\"\n";

/// F198: `@nickname` and `@tous` written in code, inline or in a block,
/// mention nobody, on send as on edit, whether the channel
/// is formatted or not; outside code, they mention.
#[tokio::test]
async fn mentions_in_code_mention_nobody_whatever_the_formatting() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let config = config_with_admin(&admin, FORMATTED_AND_RAW);
    let server = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let bob = Client::new().connect(address, "bob", None).await.unwrap();
    let bob_id = bob.welcome().user_id;
    for name in ["general", "brut"] {
        let channel = channel_named(&chief, name);
        let inline = post(&mut chief, channel, "voir `x @bob` et `ping @tous`").await;
        assert_eq!(inline.mentions, MentionSet::none(), "{name}");
        let block = post(&mut chief, channel, "```\n@bob @tous\n```\nfin").await;
        assert_eq!(block.mentions, MentionSet::none(), "{name}");
        let outside = post(&mut chief, channel, "`code` puis @bob").await;
        assert_eq!(outside.mentions, users(&[bob_id]), "{name}");

        chief
            .edit_message(outside.id, body("```\n@bob\n```"))
            .await
            .unwrap();
        let edited = edited_message(&mut chief, outside.id).await;
        assert_eq!(edited.mentions, MentionSet::none(), "{name}");
        chief
            .edit_message(inline.id, body("@tous et `x @bob`"))
            .await
            .unwrap();
        let edited = edited_message(&mut chief, inline.id).await;
        assert_eq!(edited.mentions, MentionSet::Everyone, "{name}");
        chief
            .edit_message(inline.id, body("`du @tous` seulement"))
            .await
            .unwrap();
        let edited = edited_message(&mut chief, inline.id).await;
        assert_eq!(edited.mentions, MentionSet::none(), "{name}");
    }
    server.shutdown().await;
}

/// `message_edited` of this message, received by this session.
async fn edited_message(connection: &mut Connection, id: MessageId) -> ChatMessage {
    let wanted = |message: &ServerMessage| matches!(message, ServerMessage::MessageEdited { message } if message.id == id);
    match collect_until(connection, wanted).await.pop() {
        Some(ServerMessage::MessageEdited { message }) => message,
        other => unreachable!("{other:?}"),
    }
}
