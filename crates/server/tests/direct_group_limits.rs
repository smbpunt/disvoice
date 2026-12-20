//! Size of the groups against a real server (F318): created with 2 to 9
//! others who exist, never with the requester, 10 participants and 100
//! groups at most.

mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use direct_common::{add, create_group, list, listed, members, received};
use disvoice_protocol::{ConversationKind, DirectEvent, ErrorCode, ServerMessage, UserId};
use files_common::Session;
use rusqlite::{Connection, params};
use storage_common::start_server;

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";
const DATABASE_FILE: &str = "disvoice.sqlite";

/// `count` members logged in, named `{prefix}0`, `{prefix}1`…
async fn members_named(server: std::net::SocketAddr, prefix: &str, count: usize) -> Vec<Session> {
    let mut sessions = Vec::new();
    for index in 0..count {
        let name = format!("{prefix}{index}");
        sessions.push(Session::open(server, &Client::new(), &name).await);
    }
    sessions
}

fn ids(sessions: &[Session]) -> Vec<UserId> {
    sessions.iter().map(|session| session.user_id).collect()
}

/// F318, F322: a group of three appears for each at its first message,
/// managed by its creator;
/// it grows to ten; the eleventh is refused and hears nothing.
#[tokio::test]
async fn groups_of_three_and_ten_and_the_eleventh_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut others = members_named(address, "membre", 10).await;
    let first = ids(&others[..2]);
    let group = create_group(&mut alice, &first, Some("Trio"))
        .await
        .unwrap();
    let parts = group.parts();
    assert_eq!(parts.kind, ConversationKind::Group);
    assert_eq!(parts.manager, Some(alice.user_id));
    assert_eq!(parts.name.as_ref().map(|n| n.as_str()), Some("Trio"));
    let mut expected = vec![alice.user_id, first[0], first[1]];
    expected.sort();
    assert_eq!(members(&group), expected, "same arrival: by identifier");
    let place = parts.channel_id;
    for invitee in &mut others[..2] {
        let before = received(invitee).await;
        assert!(
            !before.iter().any(|m| matches!(m, ServerMessage::Direct(_))),
            "empty: not yet (F322)"
        );
    }
    alice.send(place, Some("bonjour"), &[]).await.unwrap();
    for invitee in &mut others[..2] {
        let opened = invitee
            .wait_for(|m| {
                matches!(
                    m,
                    ServerMessage::Direct(DirectEvent::ConversationOpened { .. })
                )
            })
            .await;
        let ServerMessage::Direct(DirectEvent::ConversationOpened { conversation }) = opened else {
            unreachable!()
        };
        assert_eq!(conversation.parts().channel_id, place);
    }
    for member in ids(&others[2..9]) {
        assert_eq!(add(&mut alice, place, member).await, Ok(()));
    }
    let full = listed(&mut alice, place).await.unwrap();
    assert_eq!(members(&full).len(), 10);
    let eleventh = others[9].user_id;
    assert_eq!(
        add(&mut alice, place, eleventh).await,
        Err(ErrorCode::ConversationFull)
    );
    assert!(listed(&mut others[9], place).await.is_none());
    assert!(direct_common::chat_events(&received(&mut others[9]).await).is_empty());
    server.shutdown().await;
}

/// Writes `count` groups of `member` alone straight into the database,
/// server stopped.
fn seed_groups(data: &std::path::Path, member: UserId, count: usize) {
    let mut connection = Connection::open(data.join(DATABASE_FILE)).unwrap();
    let transaction = connection.transaction().unwrap();
    let member = i64::try_from(member.get()).unwrap();
    for _ in 0..count {
        transaction
            .execute(
                "INSERT INTO channels (category_id, name, kind, position, place)
                 VALUES (NULL, '', 'text', 0, 'group')",
                [],
            )
            .unwrap();
        let channel = transaction.last_insert_rowid();
        transaction
            .execute(
                "INSERT INTO conversations (channel_id, kind, manager_id, created_at, last_activity)
                 VALUES (?1, 'group', ?2, 0, 0)",
                params![channel, member],
            )
            .unwrap();
        transaction
            .execute(
                "INSERT INTO conversation_members (user_id, channel_id, joined_at)
                 VALUES (?1, ?2, 0)",
                params![member, channel],
            )
            .unwrap();
    }
    transaction.commit().unwrap();
}

/// F318: a member takes part in 100 groups at most: the 101st is refused,
/// to its creator as to an invitee, by creation or by addition.
#[tokio::test]
async fn the_hundred_and_first_group_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let config = || config_with_admin(&Client::new(), GENERAL);
    let (alice_client, bob_client, carol_client) = (Client::new(), Client::new(), Client::new());
    let (server, _clock) = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let alice_id = Session::open(address, &alice_client, "alice").await.user_id;
    let bob_id = Session::open(address, &bob_client, "bob").await.user_id;
    let carol_id = Session::open(address, &carol_client, "carol").await.user_id;
    server.shutdown().await;
    seed_groups(data.path(), alice_id, 99);
    seed_groups(data.path(), carol_id, 100);
    let (server, _clock) = start_server(config(), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let dave = Session::open(address, &Client::new(), "dave").await;
    let hundredth = create_group(&mut alice, &[bob_id, dave.user_id], None).await;
    let place = hundredth.unwrap().parts().channel_id;
    let refused = create_group(&mut alice, &[bob_id, dave.user_id], None).await;
    assert_eq!(refused.unwrap_err(), ErrorCode::ConversationLimitReached);
    let with_carol = create_group(&mut bob, &[carol_id, dave.user_id], None).await;
    assert_eq!(with_carol.unwrap_err(), ErrorCode::ConversationLimitReached);
    assert_eq!(
        add(&mut alice, place, carol_id).await,
        Err(ErrorCode::ConversationLimitReached)
    );
    server.shutdown().await;
}

/// F318: the requester among the invitees is an invalid frame; an unknown
/// member is unknown; nothing is created.
#[tokio::test]
async fn a_group_is_created_with_others_who_exist() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let me = alice.user_id;
    let with_me = create_group(&mut alice, &[bob.user_id, me], None).await;
    assert_eq!(with_me.unwrap_err(), ErrorCode::MalformedMessage);
    let unknown = UserId::new(999).unwrap();
    let with_unknown = create_group(&mut alice, &[bob.user_id, unknown], None).await;
    assert_eq!(with_unknown.unwrap_err(), ErrorCode::NotFound);
    assert!(list(&mut alice).await.conversations.is_empty());
    server.shutdown().await;
}
