//! "Typing" against a real server (F327, F286 extended): relayed to the
//! other participants connected who show the conversation, never to its
//! author nor to a stranger, never written to the database, never from an
//! invisible member out of voice, at most once every 3 s per conversation.

mod common;
mod direct_common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;

use std::path::Path;

use common::{Client, config_with_admin};
use direct_common::{direct_with, group_with, hide, received, typing, typings};
use disvoice_protocol::{ChannelId, ErrorCode, Status};
use files_common::Session;
use profile_common::{WITH_VOICE, join_voice};
use rusqlite::{Connection, OpenFlags};
use storage_common::start_server;

const DATABASE_FILE: &str = "disvoice.sqlite";

/// Every row of every table of the database, read beside the server.
fn snapshot(data: &Path) -> Vec<String> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
    let connection = Connection::open_with_flags(data.join(DATABASE_FILE), flags).unwrap();
    let mut tables = connection
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap();
    let names: Vec<String> = tables
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut rows = Vec::new();
    for name in names {
        let mut statement = connection
            .prepare(&format!("SELECT * FROM \"{name}\""))
            .unwrap();
        let width = statement.column_count();
        let mut cursor = statement.query([]).unwrap();
        while let Some(row) = cursor.next().unwrap() {
            let values: Vec<String> = (0..width)
                .map(|index| format!("{:?}", row.get_ref(index).unwrap()))
                .collect();
            rows.push(format!("{name}: {}", values.join(", ")));
        }
    }
    rows
}

/// F327: a "typing" reaches the other participants, not its author nor a
/// stranger; nothing of it is written; a stranger gets the answer of an
/// unknown place.
#[tokio::test]
async fn typing_reaches_the_other_participants_only() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), WITH_VOICE), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let mut dave = Session::open(address, &Client::new(), "dave").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    for session in [&mut alice, &mut bob, &mut carol, &mut dave] {
        received(session).await;
    }
    let before = snapshot(data.path());
    assert_eq!(typing(&mut alice, place).await, Ok(()));
    for other in [&mut bob, &mut carol] {
        assert_eq!(typings(&received(other).await), [(place, alice.user_id)]);
    }
    assert!(typings(&received(&mut alice).await).is_empty());
    assert!(typings(&received(&mut dave).await).is_empty());
    assert_eq!(snapshot(data.path()), before, "nothing written");
    let unknown = ChannelId::new(9_999).unwrap();
    assert_eq!(typing(&mut dave, unknown).await, Err(ErrorCode::NotFound));
    assert_eq!(typing(&mut dave, place).await, Err(ErrorCode::NotFound));
    server.shutdown().await;
}

/// F322, F325, F327: nothing reaches the other member of a direct message
/// before it appeared for them, nor a participant who hid the group.
#[tokio::test]
async fn typing_reaches_nobody_who_does_not_show_the_conversation() {
    let data = tempfile::tempdir().unwrap();
    let (server, clock) =
        start_server(config_with_admin(&Client::new(), WITH_VOICE), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let pair = direct_with(&mut alice, bob.user_id).await;
    assert_eq!(typing(&mut alice, pair).await, Ok(()));
    assert!(
        typings(&received(&mut bob).await).is_empty(),
        "not appeared"
    );
    alice.send(pair, Some("salut"), &[]).await.unwrap();
    clock.advance_seconds(3);
    assert_eq!(typing(&mut alice, pair).await, Ok(()));
    assert_eq!(typings(&received(&mut bob).await), [(pair, alice.user_id)]);
    let group = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    hide(&mut carol, group).await.unwrap();
    assert_eq!(typing(&mut alice, group).await, Ok(()));
    assert!(typings(&received(&mut carol).await).is_empty(), "hidden");
    assert_eq!(typings(&received(&mut bob).await), [(group, alice.user_id)]);
    server.shutdown().await;
}

/// F286 extended: an invisible member out of voice shows no "typing"; in
/// voice they are seen, and so is their "typing".
#[tokio::test]
async fn an_invisible_member_types_only_in_voice() {
    let data = tempfile::tempdir().unwrap();
    let (server, clock) =
        start_server(config_with_admin(&Client::new(), WITH_VOICE), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open_as(address, &Client::new(), "bob", Status::Invisible).await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    assert_eq!(typing(&mut bob, place).await, Ok(()));
    assert!(typings(&received(&mut alice).await).is_empty());
    assert_eq!(bob.ask(join_voice(&bob, "salon")).await.0, Ok(()));
    clock.advance_seconds(3);
    assert_eq!(typing(&mut bob, place).await, Ok(()));
    assert_eq!(typings(&received(&mut alice).await), [(place, bob.user_id)]);
    server.shutdown().await;
}

/// F327: more than one "typing" per conversation in 3 s is ignored; another
/// conversation counts apart.
#[tokio::test]
async fn one_typing_every_three_seconds() {
    let data = tempfile::tempdir().unwrap();
    let (server, clock) =
        start_server(config_with_admin(&Client::new(), WITH_VOICE), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let first = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let second = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    for _ in 0..3 {
        assert_eq!(typing(&mut alice, first).await, Ok(()));
    }
    assert_eq!(typing(&mut alice, second).await, Ok(()));
    clock.advance_seconds(2);
    assert_eq!(typing(&mut alice, first).await, Ok(()));
    let me = alice.user_id;
    assert_eq!(
        typings(&received(&mut bob).await),
        [(first, me), (second, me)]
    );
    clock.advance_seconds(1);
    assert_eq!(typing(&mut alice, first).await, Ok(()));
    assert_eq!(typings(&received(&mut bob).await), [(first, me)]);
    server.shutdown().await;
}

/// The text channel, a voice channel and a channel of the admins.
const WITH_SECRET: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
                           [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
                           [[channels]]\nname = \"secret\"\ntype = \"text\"\n\
                           audience = \"admins\"";

/// F74, F330: outside a conversation one takes part in, "typing" gets the
/// answer of an unknown identifier: a visible channel, a channel of the
/// admins a member does not see, an identifier that does not exist.
#[tokio::test]
async fn typing_answers_alike_outside_a_conversation() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, WITH_SECRET), data.path()).await;
    let address = server.local_addr();
    let root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let secret = root.channel("secret");
    let targets = [
        alice.channel("général"),
        secret,
        ChannelId::new(9_999).unwrap(),
    ];
    for target in targets {
        assert_eq!(typing(&mut alice, target).await, Err(ErrorCode::NotFound));
    }
    server.shutdown().await;
}
