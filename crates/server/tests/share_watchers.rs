//! Who watches a share (F460), on a real server: the sharer and the admins
//! learn it, nobody else ever does.

mod common;
mod video_common;
mod voice_common;

use common::Client;
use disvoice_protocol::{
    ClientMessage, Role, ServerMessage, SharePolicy, UserId, VideoEvent, VideoView, ViewAudio,
    ViewVersion,
};
use video_common::{received, seated, server_and_admin, start_share, start_webcam};
use voice_common::{Member, VoiceServer, full_view, join, set_views, webcam_view};

/// The lists received, in order: whose share, and who watches it.
async fn lists(member: &mut Member) -> Vec<(UserId, Vec<UserId>)> {
    let list = |message| match message {
        ServerMessage::Video(VideoEvent::ShareWatchers { user_id, watchers }) => {
            Some((user_id, watchers))
        }
        _ => None,
    };
    received(member)
        .await
        .into_iter()
        .filter_map(list)
        .collect()
}

/// Watches the share of `sharer`, even paused, and nothing else.
async fn watch(viewer: &mut Member, sharer: &Member, version: ViewVersion) {
    let audio = match version {
        ViewVersion::Paused => ViewAudio::Off,
        ViewVersion::Full | ViewVersion::Light => ViewAudio::On,
    };
    let view = VideoView {
        version,
        audio,
        ..full_view(sharer.user_id)
    };
    viewer.request(set_views(&[view])).await.unwrap();
}

/// Alice shares in the lobby, where bob is too; the server and its admin.
async fn scene() -> (VoiceServer, Member, Member, Member) {
    let (server, admin) = server_and_admin(SharePolicy::Everyone).await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let bob = seated(&server, "bob", server.lobby).await;
    alice.request(start_share()).await.unwrap();
    (server, admin, alice, bob)
}

/// F460: the sharer and an admin outside voice receive each change, a paused
/// viewer included; the other members, viewers or not, never receive any.
#[tokio::test]
async fn only_the_sharer_and_the_admins_learn_who_watches() {
    let (server, mut admin, mut alice, mut bob) = scene().await;
    let mut carol = seated(&server, "carole", server.lobby).await;
    let mut outside = Member::connect(&server, "dehors").await;
    assert_eq!(lists(&mut alice).await, [], "nobody goes without saying");
    let (alice_id, bob_id, carol_id) = (alice.user_id, bob.user_id, carol.user_id);

    watch(&mut bob, &alice, ViewVersion::Full).await;
    watch(&mut carol, &alice, ViewVersion::Paused).await;
    watch(&mut carol, &alice, ViewVersion::Light).await;
    watch(&mut carol, &alice, ViewVersion::Paused).await;
    let expected = [(alice_id, vec![bob_id]), (alice_id, vec![bob_id, carol_id])];
    assert_eq!(lists(&mut alice).await, expected);
    assert_eq!(lists(&mut admin).await, expected);
    assert_eq!(lists(&mut outside).await, []);

    // `received` ends by watching nothing any more.
    assert_eq!(lists(&mut carol).await, []);
    assert_eq!(lists(&mut alice).await, [(alice_id, vec![bob_id])]);
    bob.request(ClientMessage::LeaveVoice).await.unwrap();
    assert_eq!(lists(&mut alice).await, [(alice_id, vec![])]);
    for member in [&mut bob, &mut carol, &mut outside] {
        assert_eq!(lists(member).await, []);
    }
}

/// F460: a sharer learns nothing of the share of another; a webcam has no
/// list, even for its owner.
#[tokio::test]
async fn a_sharer_learns_only_who_watches_their_own_share() {
    let (server, _admin, mut alice, mut bob) = scene().await;
    let mut carol = seated(&server, "carole", server.lobby).await;
    bob.request(start_share()).await.unwrap();
    bob.request(start_webcam()).await.unwrap();
    watch(&mut carol, &alice, ViewVersion::Full).await;
    let expected = [(alice.user_id, vec![carol.user_id])];
    assert_eq!(lists(&mut alice).await, expected);
    assert_eq!(lists(&mut bob).await, []);
    let webcam = webcam_view(bob.user_id);
    carol.request(set_views(&[webcam])).await.unwrap();
    assert_eq!(lists(&mut alice).await, [(alice.user_id, vec![])]);
    assert_eq!(lists(&mut bob).await, []);
}

/// F460: named during a share, an admin receives the list with their new
/// state; demoted, they receive no other one.
#[tokio::test]
async fn an_admin_named_then_demoted_gains_then_loses_the_lists() {
    let (server, mut admin, alice, mut bob) = scene().await;
    let mut carol = Member::connect(&server, "carole").await;
    watch(&mut bob, &alice, ViewVersion::Full).await;
    assert_eq!(lists(&mut carol).await, []);
    let set_role = |role| ClientMessage::SetRole {
        user_id: carol.user_id,
        role,
    };
    let (promote, demote) = (set_role(Role::Admin), set_role(Role::Member));
    let watched = (alice.user_id, vec![bob.user_id]);
    let unwatched = (alice.user_id, vec![]);

    admin.request(promote).await.unwrap();
    let mut seen = received(&mut carol).await;
    seen.retain(|message| {
        matches!(
            message,
            ServerMessage::ViewRefreshed { .. }
                | ServerMessage::Video(VideoEvent::ShareWatchers { .. })
        )
    });
    let [
        ServerMessage::ViewRefreshed { .. },
        ServerMessage::Video(list),
    ] = &seen[..]
    else {
        panic!("the state, then the list: {seen:?}");
    };
    let expected = VideoEvent::ShareWatchers {
        user_id: watched.0,
        watchers: watched.1.clone(),
    };
    assert_eq!(*list, expected);
    bob.request(set_views(&[])).await.unwrap();
    assert_eq!(lists(&mut carol).await, [unwatched]);

    admin.request(demote).await.unwrap();
    watch(&mut bob, &alice, ViewVersion::Full).await;
    assert_eq!(lists(&mut carol).await, []);
    assert_eq!(lists(&mut admin).await.last(), Some(&watched));
}

/// F460: an admin who connects during a share learns who watches it; a member
/// who does so learns nothing. A share in a channel that the sharer alone
/// among the members sees stays between them and the admins.
#[tokio::test]
async fn an_admin_who_connects_learns_who_watches() {
    let chief = Client::new();
    let server = voice_common::start_with_admin(&chief).await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    alice.request(start_share()).await.unwrap();
    watch(&mut bob, &alice, ViewVersion::Full).await;
    let mut admin = Member::connect_as(&server, chief, "chef").await;
    let watched = [(alice.user_id, vec![bob.user_id])];
    assert_eq!(lists(&mut admin).await, watched);
    let mut late = Member::connect(&server, "tard").await;
    assert_eq!(lists(&mut late).await, []);
    late.request(join(server.other)).await.unwrap();
    assert_eq!(lists(&mut late).await, []);
}
