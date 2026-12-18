//! Tagline and links (T106, F293, F294, F296), against a real server: set,
//! kept in order, removed by an admin, refused to a member.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use common::{Client, config, config_with_admin};
use disvoice_protocol::{ErrorCode, LinkSite, ProfileEvent, ProfileModeration, ServerMessage};
use files_common::Session;
use profile_common::{
    GENERAL, clear_tagline, disconnected, fence, fetch_profile, is_profile_news, link,
    profile_changed, profile_moderated, remove_link, set_links, set_tagline, tagline,
};
use storage_common::start_server;

fn news(messages: &[ServerMessage]) -> Vec<ServerMessage> {
    messages
        .iter()
        .filter(|m| is_profile_news(m))
        .cloned()
        .collect()
}

/// A tagline of 100 characters is kept and read by another, then removed;
/// the same value again broadcasts nothing; 101 characters do not parse.
#[tokio::test]
async fn a_tagline_of_100_characters_then_removed() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let bob_id = bob.user_id;
    let long = "é".repeat(100);
    assert_eq!(set_tagline(&mut bob, Some(&long)).await.0, Ok(()));
    let seen = fence(&mut bob, &mut [&mut alice]).await;
    assert_eq!(news(&seen[0]), [profile_changed(bob_id)]);
    let read = fetch_profile(&mut alice, bob_id).await.unwrap();
    assert_eq!(read.tagline, Some(tagline(&long)));
    assert!(disvoice_protocol::Tagline::new("é".repeat(101)).is_err());

    assert_eq!(set_tagline(&mut bob, Some(&long)).await.0, Ok(()));
    let seen = fence(&mut bob, &mut [&mut alice]).await;
    assert!(news(&seen[0]).is_empty(), "{seen:?}");

    assert_eq!(set_tagline(&mut bob, None).await.0, Ok(()));
    let seen = fence(&mut bob, &mut [&mut alice]).await;
    assert_eq!(news(&seen[0]), [profile_changed(bob_id)]);
    assert_eq!(
        fetch_profile(&mut alice, bob_id).await.unwrap().tagline,
        None
    );
    server.shutdown().await;
}

/// Five links, one per site or not, are read back in the order given; a
/// new list replaces the whole.
#[tokio::test]
async fn five_links_keep_their_order() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let bob_id = bob.user_id;
    let links = [
        link(LinkSite::Steam, "bob"),
        link(LinkSite::Github, "bob-dev"),
        link(LinkSite::Github, "bob-pro"),
        link(LinkSite::Linkedin, "bob.martin"),
        link(LinkSite::X, "bob_x"),
    ];
    assert_eq!(set_links(&mut bob, &links).await.0, Ok(()));
    let seen = fence(&mut bob, &mut [&mut alice]).await;
    assert_eq!(news(&seen[0]), [profile_changed(bob_id)]);
    let read = fetch_profile(&mut alice, bob_id).await.unwrap();
    assert_eq!(read.links.as_slice(), links);
    let fewer = [links[3].clone(), links[0].clone()];
    assert_eq!(set_links(&mut bob, &fewer).await.0, Ok(()));
    let read = fetch_profile(&mut alice, bob_id).await.unwrap();
    assert_eq!(read.links.as_slice(), fewer);
    server.shutdown().await;
}

/// `clear_tagline` and `remove_link` by an admin: everyone hears
/// `profile_changed`; the target, if connected, then hears
/// `profile_moderated`.
#[tokio::test]
async fn an_admin_removes_and_a_connected_target_is_told() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, GENERAL);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let bob_id = bob.user_id;
    let steam = link(LinkSite::Steam, "bob");
    assert_eq!(set_tagline(&mut bob, Some("Salut")).await.0, Ok(()));
    let mine = std::slice::from_ref(&steam);
    assert_eq!(set_links(&mut bob, mine).await.0, Ok(()));
    fence(&mut admin, &mut [&mut bob]).await;

    assert_eq!(clear_tagline(&mut admin, bob_id).await.0, Ok(()));
    let removed = remove_link(&mut admin, bob_id, steam.clone()).await.0;
    assert_eq!(removed, Ok(()));
    let seen = fence(&mut admin, &mut [&mut bob]).await;
    let expected = [
        profile_changed(bob_id),
        profile_moderated(ProfileModeration::TaglineCleared),
        profile_changed(bob_id),
        profile_moderated(ProfileModeration::LinkRemoved),
    ];
    assert_eq!(news(&seen[0]), expected);
    let read = fetch_profile(&mut admin, bob_id).await.unwrap();
    assert_eq!((read.tagline, read.links.as_slice().len()), (None, 0));
    server.shutdown().await;
}

/// An admin acting on himself hears `profile_changed`, never
/// `profile_moderated`; checked behind a fence, since it would come after
/// the `ack`.
#[tokio::test]
async fn an_admin_acting_on_himself_is_not_told() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, GENERAL);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let admin_id = admin.user_id;
    let github = link(LinkSite::Github, "admin");
    assert_eq!(set_tagline(&mut admin, Some("Admin")).await.0, Ok(()));
    let mine = std::slice::from_ref(&github);
    assert_eq!(set_links(&mut admin, mine).await.0, Ok(()));
    fence(&mut carol, &mut [&mut admin]).await;

    let (cleared, mut own) = clear_tagline(&mut admin, admin_id).await;
    assert_eq!(cleared, Ok(()));
    let (removed, after) = remove_link(&mut admin, admin_id, github).await;
    assert_eq!(removed, Ok(()));
    own.extend(after);
    let seen = fence(&mut carol, &mut [&mut admin]).await;
    own.extend(seen.into_iter().flatten());
    let changed = [profile_changed(admin_id), profile_changed(admin_id)];
    assert_eq!(news(&own), changed);
    server.shutdown().await;
}

/// An admin removes the tagline and the link of an offline member: nothing
/// is kept for them, and once back they hear no late `profile_moderated`
/// and read their profile emptied.
#[tokio::test]
async fn an_offline_target_is_not_told_later() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, GENERAL);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let bob_client = Client::new();
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let bob_id = bob.user_id;
    let steam = link(LinkSite::Steam, "bob");
    assert_eq!(set_tagline(&mut bob, Some("Salut")).await.0, Ok(()));
    let mine = std::slice::from_ref(&steam);
    assert_eq!(set_links(&mut bob, mine).await.0, Ok(()));
    drop(bob);
    admin.wait_for(|m| *m == disconnected(bob_id)).await;
    assert_eq!(clear_tagline(&mut admin, bob_id).await.0, Ok(()));
    assert_eq!(remove_link(&mut admin, bob_id, steam).await.0, Ok(()));

    let mut bob = Session::open(address, &bob_client, "bob").await;
    let read = fetch_profile(&mut bob, bob_id).await.unwrap();
    assert_eq!((read.tagline, read.links.as_slice().len()), (None, 0));
    let seen = fence(&mut admin, &mut [&mut bob]).await;
    let moderated = seen[0].iter().any(|m| {
        matches!(
            m,
            ServerMessage::Profile(ProfileEvent::ProfileModerated { .. })
        )
    });
    assert!(!moderated, "{seen:?}");
    server.shutdown().await;
}

/// A member may not remove another's tagline or link, not even their own
/// through these requests; a link absent is `not_found` for an admin.
#[tokio::test]
async fn a_member_may_not_moderate_and_an_absent_link_is_not_found() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, GENERAL);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let (alice_id, bob_id) = (alice.user_id, bob.user_id);
    let steam = link(LinkSite::Steam, "bob");
    assert_eq!(set_tagline(&mut bob, Some("Salut")).await.0, Ok(()));
    assert_eq!(
        set_links(&mut bob, std::slice::from_ref(&steam)).await.0,
        Ok(())
    );
    let forbidden = Err(ErrorCode::Forbidden);
    for target in [bob_id, alice_id] {
        assert_eq!(clear_tagline(&mut alice, target).await.0, forbidden);
    }
    let removed = remove_link(&mut alice, bob_id, steam.clone()).await.0;
    assert_eq!(removed, forbidden);
    let absent = link(LinkSite::Github, "bob");
    let not_found = Err(ErrorCode::NotFound);
    assert_eq!(remove_link(&mut admin, bob_id, absent).await.0, not_found);
    let unknown = disvoice_protocol::UserId::new(9_999).unwrap();
    assert_eq!(
        remove_link(&mut admin, unknown, steam.clone()).await.0,
        not_found
    );
    assert_eq!(clear_tagline(&mut admin, unknown).await.0, not_found);
    let read = fetch_profile(&mut alice, bob_id).await.unwrap();
    assert_eq!(read.tagline, Some(tagline("Salut")));
    assert_eq!(read.links.as_slice(), [steam]);
    server.shutdown().await;
}
