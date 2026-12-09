//! Mentions sur un vrai serveur (F112, F114, F116) : mention reçue avec le
//! message, compteur de mentions d'un absent à sa connexion, recalcul à la
//! modification, canal réservé, `@tous`, et rien dans le code (F198).

mod common;
mod policy_common;
mod support;

use common::{Client, config_with_admin, start_server};
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelAudience, ChannelId, ChatMessage, MentionSet, MentionedUsers, MessageId, ServerMessage,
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

/// Non-lus d'un canal annoncés à la connexion : (messages, mentions
/// `@pseudo`, mentions `@tous`).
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

/// F112, F116 : la mention arrive avec le message ; un absent la retrouve
/// à son retour ; une modification la recalcule.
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

/// F114, F116 : `@tous` d'un admin mentionne chaque lecteur, d'un membre
/// personne ; un membre n'est pas mentionné dans un canal réservé, qu'il
/// ne lit pas.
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
        .set_channel_audience(reserved, ChannelAudience::Admins)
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
    assert_eq!(unread_of(&bob, general), (1, 0, 1), "le @tous du chef");
    assert_eq!(unread_of(&bob, reserved), (0, 0, 0));
}

/// Un canal mis en forme et un canal en texte brut (F199).
const FORMATTED_AND_RAW: &str = "[[channels]]\nname = \"general\"\ntype = \"text\"\n\
                                 [[channels]]\nname = \"brut\"\ntype = \"text\"\n\
                                 formatting = \"disabled\"\n";

/// F198 : `@pseudo` et `@tous` écrits dans du code, en ligne ou en bloc, ne
/// mentionnent personne, à l'envoi comme à la modification, que le canal
/// soit mis en forme ou non ; hors du code, ils mentionnent.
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

/// `message_edited` de ce message, reçu par cette session.
async fn edited_message(connection: &mut Connection, id: MessageId) -> ChatMessage {
    let wanted = |message: &ServerMessage| matches!(message, ServerMessage::MessageEdited { message } if message.id == id);
    match collect_until(connection, wanted).await.pop() {
        Some(ServerMessage::MessageEdited { message }) => message,
        other => unreachable!("{other:?}"),
    }
}
