//! Removing a profile picture and switching pictures off, against a real
//! server (T108, F301, F302, F312): by oneself, by an admin on anyone
//! (connected, offline, banned), never by a member on another; pictures
//! off refuse the member, hide every picture and still weigh.

mod avatar_common;
mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;

use avatar_common::{
    GENERAL, begin, download, give, next_change, png, remove, send, set, switch_pictures_off,
    told_removed,
};
use common::{Client, config_with_admin};
use disvoice_protocol::{
    BanDuration, ClientMessage, ErrorCode, ProfileEvent, QuotaScope, ServerMessage,
};
use files_common::{Session, file, stored_files};
use profile_common::{disconnected, fence, fetch_profile};
use storage_common::{fetch, quotas, set_limits, start_server};

/// F301: a member removes their own picture, everyone hears it, the picture
/// leaves the disk; again, or without a picture: `not_found`; never the
/// picture of another; no `profile_moderated` for oneself.
#[tokio::test]
async fn a_member_removes_their_own_picture_only() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let (alice_id, bob_id) = (alice.user_id, bob.user_id);
    let avatar = give(&mut alice, address, &png(50, 1)).await;
    assert_eq!(
        next_change(&mut bob, &[], alice_id).await,
        Some(avatar.clone())
    );
    give(&mut bob, address, &png(50, 2)).await;
    assert_eq!(
        remove(&mut alice, bob_id).await.0,
        Err(ErrorCode::Forbidden)
    );
    let (answer, before) = remove(&mut alice, alice_id).await;
    assert_eq!(answer, Ok(()));
    assert_eq!(next_change(&mut alice, &before, alice_id).await, None);
    assert_eq!(next_change(&mut bob, &[], alice_id).await, None);
    let seen = fence(&mut bob, &mut [&mut alice]).await;
    assert!(!seen[0].iter().any(told_removed), "{seen:?}");
    assert_eq!(
        download(address, Some(&bob.token), &avatar).await.status,
        404
    );
    assert_eq!(stored_files(data.path()), 1, "only the picture of bob");
    assert_eq!(
        remove(&mut alice, alice_id).await.0,
        Err(ErrorCode::NotFound)
    );
    let profile = fetch_profile(&mut bob, alice_id).await.unwrap();
    assert_eq!(profile.avatar, None);
    server.shutdown().await;
}

/// F302: an admin removes the picture of a connected member, who alone is
/// told by `profile_moderated`; of an offline member; of a banned one; their
/// own, without `profile_moderated`.
#[tokio::test]
async fn an_admin_removes_the_picture_of_anyone() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob_client = Client::new();
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let (alice_id, bob_id, carol_id) = (alice.user_id, bob.user_id, carol.user_id);
    give(&mut alice, address, &png(40, 1)).await;
    give(&mut bob, address, &png(40, 2)).await;
    give(&mut carol, address, &png(40, 3)).await;
    give(&mut admin, address, &png(40, 4)).await;

    let (answer, before) = remove(&mut admin, alice_id).await;
    assert_eq!(answer, Ok(()));
    assert_eq!(next_change(&mut admin, &before, alice_id).await, None);
    assert_eq!(next_change(&mut alice, &[], alice_id).await, None);
    alice.wait_for(told_removed).await;
    let seen = fence(&mut admin, &mut [&mut bob]).await;
    assert!(!seen[0].iter().any(told_removed), "only the target is told");

    drop(bob);
    admin.wait_for(|m| *m == disconnected(bob_id)).await;
    assert_eq!(remove(&mut admin, bob_id).await.0, Ok(()), "offline");
    assert_eq!(next_change(&mut admin, &[], bob_id).await, None);
    // Back, Bob has no picture and is told nothing late.
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let me = bob.server.users.iter().find(|u| u.user_id == bob_id);
    assert_eq!(me.map(|u| u.avatar.clone()), Some(None));
    let seen = fence(&mut admin, &mut [&mut bob]).await;
    assert!(!seen[0].iter().any(told_removed), "{seen:?}");
    let ban = ClientMessage::Ban {
        user_id: carol_id,
        duration: BanDuration::Permanent,
    };
    admin.ask(ban).await.0.unwrap();
    assert_eq!(remove(&mut admin, carol_id).await.0, Ok(()), "banned");
    assert_eq!(
        stored_files(data.path()),
        1,
        "only the picture of the admin"
    );

    let admin_id = admin.user_id;
    let (answer, before) = remove(&mut admin, admin_id).await;
    assert_eq!(answer, Ok(()));
    assert_eq!(next_change(&mut admin, &before, admin_id).await, None);
    let seen = fence(&mut alice, &mut [&mut admin]).await;
    assert!(!seen[0].iter().any(told_removed), "not for oneself");
    assert_eq!(
        remove(&mut admin, admin_id).await.0,
        Err(ErrorCode::NotFound)
    );
    assert_eq!(stored_files(data.path()), 0);
    server.shutdown().await;
}

/// F312: pictures off refuse a new picture and the removal of one's own,
/// answer `404` to everyone, admins included, while the identifiers are
/// still given; an admin may still remove one; they still count in the
/// quotas and the storage.
#[tokio::test]
async fn pictures_off_are_hidden_but_still_weigh() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let alice_picture = give(&mut alice, address, &png(500, 1)).await;
    give(&mut bob, address, &png(300, 2)).await;
    let early = send(&mut alice, address, &png(10, 5)).await;
    let mut admin = Session::open(address, &admin_client, "admin").await;
    switch_pictures_off(&mut admin).await;
    let features_off = |m: &ServerMessage| {
        matches!(
            m,
            ServerMessage::Profile(ProfileEvent::ProfileFeaturesChanged { .. })
        )
    };
    bob.wait_for(features_off).await;
    let general = alice.channel("général");
    let (alice_id, bob_id) = (alice.user_id, bob.user_id);
    let disabled = Err(ErrorCode::ProfilePartDisabled);
    assert_eq!(begin(&mut alice, 10).await.map(|_| ()), disabled);
    assert_eq!(begin(&mut admin, 10).await.map(|_| ()), disabled);
    assert_eq!(remove(&mut alice, alice_id).await.0, disabled);
    assert_eq!(set(&mut alice, early).await.0, disabled, "received before");
    assert_eq!(
        remove(&mut bob, alice_id).await.0,
        Err(ErrorCode::Forbidden)
    );
    let carol = Session::open(address, &Client::new(), "carol").await;
    let listed = carol.server.users.iter().find(|u| u.user_id == alice_id);
    assert_eq!(
        listed.and_then(|u| u.avatar.clone()),
        Some(alice_picture.clone())
    );
    for token in [&alice.token, &admin.token] {
        let served = download(address, Some(token), &alice_picture).await;
        assert_eq!(served.status, 404);
    }

    set_limits(&mut admin, quotas(Some(1000), Some(500)))
        .await
        .unwrap();
    assert_eq!(
        alice.begin(general, file("a", 1)).await,
        Err(ErrorCode::StorageQuotaReached {
            scope: QuotaScope::Member
        })
    );
    assert_eq!(
        bob.begin(general, file("b", 201)).await,
        Err(ErrorCode::StorageQuotaReached {
            scope: QuotaScope::Server
        })
    );
    assert_eq!(fetch(&mut admin).await.unwrap().avatars_bytes, 800);

    assert_eq!(remove(&mut admin, bob_id).await.0, Ok(()));
    bob.wait_for(told_removed).await;
    assert_eq!(fetch(&mut admin).await.unwrap().avatars_bytes, 500);
    assert_eq!(
        stored_files(data.path()),
        2,
        "the picture and the refused upload"
    );
    server.shutdown().await;
}
