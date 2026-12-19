//! What a participant removed from a group keeps, against a real server
//! (F318, F320): nothing, neither their pending uploads towards it, nor
//! their own old messages, nor its "typing" and updates; and who manages a
//! group: its manager only, an admin as any other participant.

mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use direct_common::{add, chat_events, group_with, received, remove, rename, typing};
use disvoice_protocol::{ClientMessage, ErrorCode};
use files_common::{Session, file, put};
use storage_common::start_server;

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// F320: removed, a member's pending upload towards the group is erased,
/// and one towards a channel is kept.
#[tokio::test]
async fn a_removed_member_loses_their_pending_uploads_there() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let general = bob.channel("général");
    let towards_group = bob.begin(place, file("a.txt", 3)).await.unwrap();
    let towards_channel = bob.begin(general, file("b.txt", 3)).await.unwrap();
    assert_eq!(remove(&mut alice, place, bob.user_id).await, Ok(()));
    let status = |upload| async move {
        let path = format!("/uploads/{upload}");
        put(address, Some(&bob.token), &path, b"abc").await.status
    };
    assert_eq!(status(towards_group).await, 404);
    assert_eq!(status(towards_channel).await, 204);
    server.shutdown().await;
}

/// F320: removed, a member no longer edits nor deletes their own old
/// messages there (`not_found`), and hears neither "typing" nor updates of
/// the group.
#[tokio::test]
async fn a_removed_member_touches_and_hears_nothing_more() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let mine = bob.send(place, Some("à moi"), &[]).await.unwrap();
    assert_eq!(remove(&mut alice, place, bob.user_id).await, Ok(()));
    received(&mut bob).await;
    let edited = bob.edit(mine.id, Some("modifié"), &[]).await;
    assert_eq!(edited.unwrap_err(), ErrorCode::NotFound);
    let delete = ClientMessage::DeleteMessage {
        message_id: mine.id,
    };
    assert_eq!(bob.ask(delete).await.0, Err(ErrorCode::NotFound));
    assert_eq!(typing(&mut alice, place).await, Ok(()));
    assert_eq!(rename(&mut alice, place, Some("Sans Bob")).await, Ok(()));
    let seen = received(&mut bob).await;
    assert!(chat_events(&seen).is_empty(), "{seen:?}");
    server.shutdown().await;
}

/// F318, F330: an admin manages no group they do not manage: `forbidden`
/// as a participant, `not_found` otherwise.
#[tokio::test]
async fn an_admin_manages_only_the_groups_they_manage() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let with_root = group_with(&mut alice, &[bob.user_id, root.user_id]).await;
    let without_root = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    for (place, expected) in [
        (with_root, ErrorCode::Forbidden),
        (without_root, ErrorCode::NotFound),
    ] {
        assert_eq!(
            add(&mut root, place, carol.user_id).await,
            Err(expected.clone())
        );
        assert_eq!(
            remove(&mut root, place, bob.user_id).await,
            Err(expected.clone())
        );
        assert_eq!(
            rename(&mut root, place, Some("Admin")).await,
            Err(expected.clone())
        );
    }
    server.shutdown().await;
}
