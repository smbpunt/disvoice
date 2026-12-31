//! Rights and settings of the music and videos from a client (F541, F542,
//! F546), against a real server: set by the admins only, live, seen by the
//! others and by a newcomer, still there after a restart.

mod common;
mod files_common;
mod playback_common;
mod raw_common;

use common::{Client, config_with_admin, start_server};
use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelId, ChannelKind, CompanionState, ErrorCode, PlaybackPolicy, SharePolicy,
};
use files_common::Session;
use playback_common::{
    KEY, OFF, ON, heard, next_right, next_status, next_switch, right, set_right, status, status_of,
    switch, switched, welcomed,
};

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
     [[channels]]\nname = \"salon\"\ntype = \"voice\"\nshare = \"admins\"\nwebcam = \"nobody\"\n\
     [[channels]]\nname = \"jeu\"\ntype = \"voice\"";

/// F542: on for a new server; switched off by an admin, everyone hears it
/// but the status is not for the members; the state already set is acknowledged
/// without being told again; a restart keeps it.
#[tokio::test]
async fn an_admin_switches_the_function_for_everyone() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    assert_eq!(bob.server.features.playback, ON);
    assert_eq!(bob.server.features.music, OFF);

    switch(&mut root, OFF).await.unwrap();
    switch(&mut root, OFF).await.unwrap();
    let to_bob = heard(&mut bob, address, "un").await;
    let states: Vec<_> = to_bob.iter().filter_map(switched).collect();
    assert_eq!(states, [OFF], "told once");
    assert!(!to_bob.iter().any(|m| status_of(m).is_some()), "{to_bob:?}");
    let expected = (OFF, CompanionState::NotConfigured);
    assert_eq!(status(&mut root).await, Ok(expected.clone()));
    let state = welcomed(address, "deux").await;
    assert_eq!(state.features.playback, OFF);
    // The rights of the channels are kept.
    assert_eq!(right(&state, "salon"), PlaybackPolicy::Everyone);
    server.shutdown().await;

    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob2").await;
    assert_eq!(root.server.features.playback, OFF);
    assert_eq!(status(&mut root).await, Ok(expected));
    switch(&mut root, ON).await.unwrap();
    assert_eq!(next_switch(&mut bob).await, ON);
    server.shutdown().await;
}

/// F541: the right of a voice channel is set by an admin, told to the others
/// at once, without touching the rights of the videos nor the other
/// channels; a restart keeps it.
#[tokio::test]
async fn an_admin_sets_the_right_of_a_channel() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let lobby = root.channel("salon");
    for policy in [
        PlaybackPolicy::Admins,
        PlaybackPolicy::Everyone,
        PlaybackPolicy::Nobody,
    ] {
        set_right(&mut root, lobby, policy).await.unwrap();
        assert_eq!(next_right(&mut bob, "salon").await, policy);
    }
    let state = welcomed(address, "dave").await;
    let channel = state.channels.iter().find(|c| c.id == lobby).unwrap();
    let ChannelKind::Voice {
        share,
        webcam,
        playback,
        ..
    } = channel.kind
    else {
        panic!("voice expected")
    };
    assert_eq!((share, webcam), (SharePolicy::Admins, SharePolicy::Nobody));
    assert_eq!(playback, PlaybackPolicy::Nobody);
    assert_eq!(right(&state, "jeu"), PlaybackPolicy::Everyone);

    let text = root.channel("général");
    let text = set_right(&mut root, text, PlaybackPolicy::Admins).await;
    assert_eq!(text, Err(ErrorCode::InvalidState));
    let unknown = ChannelId::new(99).unwrap();
    let unknown = set_right(&mut root, unknown, PlaybackPolicy::Admins).await;
    assert_eq!(unknown, Err(ErrorCode::NotFound));
    server.shutdown().await;

    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let state = welcomed(server.local_addr(), "erin").await;
    assert_eq!(right(&state, "salon"), PlaybackPolicy::Nobody);
    server.shutdown().await;
}

/// F541, F542, F546: a member is refused the three requests, nothing changes
/// and nobody hears anything; an admin who is demoted becomes one at once.
#[tokio::test]
async fn a_member_is_refused_and_changes_nothing() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let lobby = bob.channel("salon");
    let forbidden = Err(ErrorCode::Forbidden);
    let refused = async |bob: &mut Session| {
        assert_eq!(switch(bob, OFF).await, forbidden);
        assert_eq!(status(bob).await, Err(ErrorCode::Forbidden));
        let right = set_right(bob, lobby, PlaybackPolicy::Nobody).await;
        assert_eq!(right, forbidden);
    };
    refused(&mut bob).await;
    // Not even the existence of a channel is told.
    let unknown = ChannelId::new(99).unwrap();
    let unknown = set_right(&mut bob, unknown, PlaybackPolicy::Nobody).await;
    assert_eq!(unknown, forbidden);
    let to_root = heard(&mut root, address, "un").await;
    let told = |m: &_| switched(m).is_some() || status_of(m).is_some();
    assert!(!to_root.iter().any(told), "{to_root:?}");

    for role in [Role::Admin, Role::Member] {
        let user_id = bob.user_id;
        let request = common::roles::set_role(user_id, role);
        root.ask(request).await.0.unwrap();
        if role == Role::Admin {
            let known = (ON, CompanionState::NotConfigured);
            assert_eq!(status(&mut bob).await, Ok(known));
        }
    }
    refused(&mut bob).await;
    let state = welcomed(address, "deux").await;
    assert_eq!(state.features.playback, ON);
    assert_eq!(right(&state, "salon"), PlaybackPolicy::Everyone);
    server.shutdown().await;
}

/// F545, F546: a music program declared by the configuration, and never seen,
/// is `absent`; the function still has no music.
#[tokio::test]
async fn a_declared_program_is_absent() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let blocks = format!("[playback]\ncompanion_key = \"{KEY}\"\n{CHANNELS}");
    let server = start_server(config_with_admin(&admin, &blocks), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let ada = admin_of(&mut root, address).await;
    let mut second = Session::open(address, &ada, "ada").await;
    assert_eq!(status(&mut root).await, Ok((ON, CompanionState::Absent)));
    assert_eq!(root.server.features.music, OFF);
    // The status goes to the other admins too.
    switch(&mut root, OFF).await.unwrap();
    assert_eq!(
        next_status(&mut second).await,
        (OFF, CompanionState::Absent)
    );
    server.shutdown().await;
}

/// A new identity, promoted admin by `root`.
async fn admin_of(root: &mut Session, address: std::net::SocketAddr) -> Client {
    let client = Client::new();
    let user_id = Session::open(address, &client, "ada").await.user_id;
    let role = Role::Admin;
    let request = common::roles::set_role(user_id, role);
    root.ask(request).await.0.unwrap();
    client
}
