//! Purge and storage of the direct messages (T126, F369, F370), against a
//! real server: the plan of the purge is what leaves, pinned spared, a
//! member is refused, the cleanups of the channels touch no conversation,
//! the line « Messages privés » of the storage is exact without naming
//! any conversation, and a participant who arrived after what left learns
//! nothing of it.

mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod retention_common;
mod storage_common;

use common::{Client, config_with_admin};
use direct_common::{add, create_group, direct_with, listed};
use disvoice_protocol::{
    ChannelId, CleanupAction, CleanupCount, CleanupTarget, ClientMessage, Days, DirectStorage,
    ErrorCode, Retention, ServerMessage, StorageReport,
};
use files_common::Session;
use retention_common::direct_storage;
use storage_common::{
    DAY, apply, fetch, history, pin, plan, post, seed_messages, start_server, until,
};

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

fn week() -> Days {
    Days::new(7).unwrap()
}

fn count(messages: u64, files: u64, bytes: u64) -> CleanupCount {
    CleanupCount {
        messages,
        files,
        bytes,
    }
}

/// F370: purging the direct messages of more than 7 days counts first,
/// then removes exactly that: the old messages of a direct message and of
/// a group with their files, not a pinned one, not a recent one, nothing
/// of a channel. A member is refused both.
#[tokio::test]
async fn the_purge_removes_what_its_plan_announced() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let general = root.channel("général");
    post(&mut root, address, general, Some("public"), &[&[9; 50]]).await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let group = empty_group(&mut alice, &[bob.user_id, carol.user_id]).await;
    post(
        &mut alice,
        address,
        place,
        Some("vieux"),
        &[&[1; 10], &[2; 5]],
    )
    .await;
    let kept = post(&mut alice, address, place, Some("épinglé"), &[&[3; 7]]).await;
    pin(&mut alice, kept.id).await;
    post(&mut alice, address, group, None, &[&[4; 20]]).await;
    clock.advance_seconds(10 * DAY);
    let young = post(&mut alice, address, place, Some("récent"), &[]).await;
    let target = CleanupTarget::DirectMessagesOlderThan { days: week() };
    let action = CleanupAction::DirectMessagesOlderThan { days: week() };
    assert_eq!(plan(&mut alice, target).await, Err(ErrorCode::Forbidden));
    assert_eq!(apply(&mut alice, action).await, Err(ErrorCode::Forbidden));
    let planned = plan(&mut root, target).await.unwrap();
    assert_eq!(planned, count(2, 3, 35));
    assert_eq!(apply(&mut root, action).await, Ok(planned));
    let left: Vec<_> = history(&mut alice, place)
        .await
        .iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(left, [young.id, kept.id]);
    assert!(history(&mut alice, group).await.is_empty());
    assert_eq!(history(&mut root, general).await.len(), 1);
    assert_eq!(plan(&mut root, target).await, Ok(count(0, 0, 0)));
    server.shutdown().await;
}

/// F370, F330: emptying a channel or removing its files leaves the
/// conversations; a cleanup of a channel aimed at a conversation is a
/// cleanup of an unknown channel.
#[tokio::test]
async fn the_cleanups_of_channels_touch_no_conversation() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let general = root.channel("général");
    post(&mut root, address, general, Some("public"), &[&[9; 50]]).await;
    let place = direct_with(&mut alice, bob.user_id).await;
    post(&mut alice, address, place, Some("privé"), &[&[1; 10]]).await;
    let files = CleanupAction::ChannelFiles {
        channel_id: general,
    };
    assert_eq!(apply(&mut root, files).await, Ok(count(0, 1, 50)));
    let empty = CleanupAction::ChannelMessages {
        channel_id: general,
    };
    assert_eq!(apply(&mut root, empty).await, Ok(count(1, 0, 0)));
    assert!(history(&mut root, general).await.is_empty());
    let private = history(&mut alice, place).await;
    assert_eq!(private.len(), 1);
    assert_eq!(private[0].content.attachments().len(), 1);
    for target in [
        CleanupTarget::ChannelMessages { channel_id: place },
        CleanupTarget::ChannelFiles { channel_id: place },
        CleanupTarget::Retention {
            channel_id: place,
            keep_files: Retention::Days7,
            keep_messages: Retention::Days7,
        },
    ] {
        assert_eq!(plan(&mut root, target).await, Err(ErrorCode::NotFound));
    }
    let unknown = CleanupAction::ChannelMessages { channel_id: place };
    assert_eq!(apply(&mut root, unknown).await, Err(ErrorCode::NotFound));
    assert_eq!(history(&mut alice, place).await.len(), 1);
    server.shutdown().await;
}

fn storage(conversations: u64, messages: u64, files: u64, bytes: u64) -> DirectStorage {
    DirectStorage {
        conversations,
        messages,
        files,
        bytes,
    }
}

/// Does the report name `place` anywhere?
fn names(report: &StorageReport, place: ChannelId) -> bool {
    let text = serde_json::to_string(report).unwrap();
    let listed = report.channels.iter().any(|c| c.channel_id == place)
        || report.largest.iter().any(|f| f.channel_id == place);
    listed || text.contains(&format!("\"channel_id\":{place}"))
}

/// F369: the line counts the conversations, their messages, their files
/// and their weight, exactly, after sending and after deleting; the
/// conversations are absent from the channels and from the largest files.
#[tokio::test]
async fn the_storage_counts_the_direct_messages_without_naming_them() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let general = root.channel("général");
    post(&mut root, address, general, Some("public"), &[&[9; 5]]).await;
    assert_eq!(direct_storage(&mut root).await, storage(0, 0, 0, 0));
    let place = direct_with(&mut alice, bob.user_id).await;
    let group = empty_group(&mut alice, &[bob.user_id, carol.user_id]).await;
    let big = post(&mut alice, address, place, Some("gros"), &[&[1; 4_000]]).await;
    post(
        &mut alice,
        address,
        group,
        Some("salut"),
        &[&[2; 30], &[3; 12]],
    )
    .await;
    post(&mut alice, address, group, Some("texte"), &[]).await;
    let report = fetch(&mut root).await.unwrap();
    assert_eq!(report.direct_messages, storage(2, 3, 3, 4_042));
    assert!(
        report.files_bytes >= 4_047,
        "the files of the conversations count"
    );
    assert!(
        !names(&report, place) && !names(&report, group),
        "{report:?}"
    );
    let delete = ClientMessage::DeleteMessage { message_id: big.id };
    assert_eq!(alice.ask(delete).await.0, Ok(()));
    assert_eq!(direct_storage(&mut root).await, storage(2, 2, 2, 42));
    server.shutdown().await;
}

/// F370, T117: a purge longer than one page of 100 runs page after page to
/// the end; the participant learns it by one `history_reset`.
#[tokio::test]
async fn a_long_purge_runs_page_after_page() {
    let data = tempfile::tempdir().unwrap();
    let config = |admin: &Client| config_with_admin(admin, GENERAL);
    let (admin, alice_client, bob_client) = (Client::new(), Client::new(), Client::new());
    let (server, _clock) = start_server(config(&admin), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let bob = Session::open(address, &bob_client, "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    alice.send(place, Some("premier"), &[]).await.unwrap();
    let author = alice.user_id;
    server.shutdown().await;
    seed_messages(data.path(), place, author, 249);
    let (server, clock) = start_server(config(&admin), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut bob = Session::open(address, &bob_client, "bob").await;
    assert_eq!(direct_storage(&mut root).await.messages, 250);
    clock.advance_seconds(10 * DAY);
    let action = CleanupAction::DirectMessagesOlderThan { days: week() };
    assert_eq!(apply(&mut root, action).await, Ok(count(250, 0, 0)));
    let reset = |m: &disvoice_protocol::ServerMessage| {
        matches!(m, disvoice_protocol::ServerMessage::HistoryReset { channel_id }
            if *channel_id == place)
    };
    bob.wait_for(reset).await;
    assert!(history(&mut alice, place).await.is_empty());
    assert_eq!(direct_storage(&mut root).await.messages, 0);
    server.shutdown().await;
}

/// F320, F370: in a group, the purge resets the history of the
/// participants who could read what left, not of carol, added after: she
/// has the group in her list and receives the message sent after.
#[tokio::test]
async fn a_participant_added_after_learns_nothing_of_the_purge() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let dave = Session::open(address, &Client::new(), "dave").await;
    let group = empty_group(&mut alice, &[bob.user_id, dave.user_id]).await;
    for text in ["un", "deux"] {
        alice.send(group, Some(text), &[]).await.unwrap();
    }
    add(&mut alice, group, carol.user_id).await.unwrap();
    assert!(listed(&mut carol, group).await.is_some(), "in her list");
    clock.advance_seconds(10 * DAY);
    let action = CleanupAction::DirectMessagesOlderThan { days: week() };
    assert_eq!(apply(&mut root, action).await, Ok(count(2, 0, 0)));
    let reset = |m: &ServerMessage| matches!(m, ServerMessage::HistoryReset { channel_id } if *channel_id == group);
    bob.wait_for(reset).await;
    let witness = alice.send(group, Some("après"), &[]).await.unwrap();
    let seen = until(
        &mut carol,
        |m| matches!(m, ServerMessage::MessageCreated { message } if message.id == witness.id),
    )
    .await;
    assert!(!seen.iter().any(reset), "{seen:?}");
    server.shutdown().await;
}

/// A group of `session` with `user_ids` where nothing is written yet: its
/// first message, written by the test, makes it appear (F322).
async fn empty_group(session: &mut Session, user_ids: &[disvoice_protocol::UserId]) -> ChannelId {
    let group = create_group(session, user_ids, None).await.unwrap();
    group.parts().channel_id
}
