//! Webcams announced on a real server, without media: right, number and
//! stop by an admin (F457, F470, F474, F477). Departures: see
//! `webcam_departures.rs`; media: see `webcam_relay.rs`.

mod common;
mod video_common;
mod voice_common;

use disvoice_protocol::{
    ClientMessage, ErrorCode, Role, ServerMessage, ShareEnd, SharePolicy, ShareStopReason,
    VideoEvent, VideoLimits, WebcamInfo, WebcamsPerChannel,
};
use video_common::{
    received, seated, server_and_admin, share_stopped, start_share, start_webcam, state_seen,
    stop_webcam, webcam_stopped,
};
use voice_common::{Member, join, set_limits, start};

/// F470, F474, number: 8 webcams per channel and the ninth refused, which the
/// shares do not count in; another channel has its own 8. A place given back
/// is taken again.
#[tokio::test]
async fn the_ninth_webcam_is_refused() {
    let server = start().await;
    let lobby = server.lobby;
    let mut members = Vec::new();
    for index in 1..=8 {
        let mut member = seated(&server, &format!("membre{index}"), lobby).await;
        member.request(start_webcam()).await.unwrap();
        members.push(member);
    }
    members[0].request(start_share()).await.unwrap();
    let mut ninth = seated(&server, "neuvieme", lobby).await;
    let refused = ninth.request(start_webcam()).await;
    assert_eq!(refused, Err(ErrorCode::WebcamLimitReached));
    ninth.request(start_share()).await.unwrap();

    let listed = state_seen(&server).await.webcams;
    let expected: Vec<WebcamInfo> = members
        .iter()
        .map(|member| WebcamInfo {
            user_id: member.user_id,
            channel_id: lobby,
        })
        .collect();
    assert_eq!(listed, expected);
    let announced = received(&mut members[0]).await;
    let refused_id = ninth.user_id;
    assert!(
        !announced.iter().any(|message| matches!(message,
        ServerMessage::Video(VideoEvent::WebcamStarted { user_id, .. }) if *user_id == refused_id))
    );

    let second = members[1].user_id;
    members[1].request(stop_webcam(second)).await.unwrap();
    ninth.request(start_webcam()).await.unwrap();
    let mut elsewhere = seated(&server, "ailleurs", server.other).await;
    elsewhere.request(start_webcam()).await.unwrap();
}

/// F470, F474: a lowered number turns off no webcam; only the next ones are
/// refused, until the channel is below it.
#[tokio::test]
async fn a_lowered_number_turns_off_nothing() {
    let (server, mut admin) = server_and_admin(SharePolicy::Everyone).await;
    let mut members = Vec::new();
    for name in ["un", "deux", "trois"] {
        members.push(seated(&server, name, server.lobby).await);
    }
    for member in &mut members[..2] {
        member.request(start_webcam()).await.unwrap();
    }
    received(&mut members[0]).await;
    let lowered = VideoLimits {
        webcams_per_channel: WebcamsPerChannel::new(1).unwrap(),
        ..VideoLimits::default()
    };
    admin.request(set_limits(lowered)).await.unwrap();
    let told = ServerMessage::Video(VideoEvent::VideoLimitsChanged { limits: lowered });
    let heard = received(&mut members[0]).await;
    assert_eq!(heard, [told], "nothing stops");
    assert_eq!(state_seen(&server).await.webcams.len(), 2);
    // Beyond the number, then at it.
    for index in 0..2 {
        let refused = members[2].request(start_webcam()).await;
        assert_eq!(refused, Err(ErrorCode::WebcamLimitReached), "{index}");
        let own = stop_webcam(members[index].user_id);
        members[index].request(own).await.unwrap();
    }
    members[2].request(start_webcam()).await.unwrap();
}

/// F474, right: a webcam without the right of the channel is refused, that of
/// the shares being apart; F476: whoever loses it by a demotion sees theirs
/// stop, not their share.
#[tokio::test]
async fn a_webcam_needs_the_right_of_the_channel() {
    let (server, mut admin) = server_and_admin(SharePolicy::Admins).await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let refused = alice.request(start_webcam()).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    alice.request(start_share()).await.unwrap();
    assert!(state_seen(&server).await.webcams.is_empty());

    let set_role = |role| ClientMessage::SetRole {
        user_id: alice.user_id,
        role,
    };
    let (promote, demote) = (set_role(Role::Admin), set_role(Role::Member));
    admin.request(promote).await.unwrap();
    alice.request(start_webcam()).await.unwrap();
    admin.request(demote).await.unwrap();
    let lost = webcam_stopped(alice.user_id, server.lobby, ShareStopReason::NotAllowed);
    alice.expect(|message| *message == lost).await;
    let refused = alice.request(start_webcam()).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    let state = state_seen(&server).await;
    assert_eq!((state.webcams.len(), state.shares.len()), (0, 1));

    let (server, mut admin) = server_and_admin(SharePolicy::Nobody).await;
    admin.request(join(server.lobby)).await.unwrap();
    let refused = admin.request(start_webcam()).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden), "nobody");
}

/// Outside voice or already on, `invalid_state`; not on, `not_found`.
#[tokio::test]
async fn a_webcam_out_of_state_is_refused() {
    let server = start().await;
    let mut alice = Member::connect(&server, "alice").await;
    let alice_id = alice.user_id;
    let outside = alice.request(start_webcam()).await;
    assert_eq!(outside, Err(ErrorCode::InvalidState));
    alice.request(join(server.lobby)).await.unwrap();
    let absent = alice.request(stop_webcam(alice_id)).await;
    assert_eq!(absent, Err(ErrorCode::NotFound));
    alice.request(start_webcam()).await.unwrap();
    let twice = alice.request(start_webcam()).await;
    assert_eq!(twice, Err(ErrorCode::InvalidState));
    assert_eq!(state_seen(&server).await.webcams.len(), 1);
}

/// F457: one person has a share and a webcam at once; stopping one says
/// nothing of the other.
#[tokio::test]
async fn a_share_and_a_webcam_stop_apart() {
    let server = start().await;
    let lobby = server.lobby;
    let mut alice = seated(&server, "alice", lobby).await;
    let mut watcher = Member::connect(&server, "temoin").await;
    let alice_id = alice.user_id;
    let stop_share = ClientMessage::StopShare {
        user_id: alice_id,
        reason: ShareEnd::Requested,
    };
    alice.request(start_share()).await.unwrap();
    alice.request(start_webcam()).await.unwrap();
    received(&mut watcher).await;

    alice.request(stop_share.clone()).await.unwrap();
    let share = share_stopped(alice_id, lobby, ShareStopReason::Stopped);
    assert_eq!(received(&mut watcher).await, [share]);
    let state = state_seen(&server).await;
    assert_eq!((state.shares.len(), state.webcams.len()), (0, 1));

    alice.request(start_share()).await.unwrap();
    received(&mut watcher).await;
    alice.request(stop_webcam(alice_id)).await.unwrap();
    let webcam = webcam_stopped(alice_id, lobby, ShareStopReason::Stopped);
    assert_eq!(received(&mut watcher).await, [webcam]);
    let state = state_seen(&server).await;
    assert_eq!((state.shares.len(), state.webcams.len()), (1, 0));
}

/// F477: an admin turns off the webcam of another, who is told and can turn
/// it on again; another member cannot.
#[tokio::test]
async fn an_admin_turns_off_the_webcam_of_another() {
    let (server, mut admin) = server_and_admin(SharePolicy::Everyone).await;
    let lobby = server.lobby;
    let mut alice = seated(&server, "alice", lobby).await;
    let mut bob = seated(&server, "bob", lobby).await;
    let alice_id = alice.user_id;
    alice.request(start_webcam()).await.unwrap();
    let refused = bob.request(stop_webcam(alice_id)).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    received(&mut alice).await;

    admin.request(stop_webcam(alice_id)).await.unwrap();
    let told = webcam_stopped(alice_id, lobby, ShareStopReason::StoppedByAdmin);
    assert_eq!(received(&mut alice).await, [told]);
    let again = admin.request(stop_webcam(alice_id)).await;
    assert_eq!(again, Err(ErrorCode::NotFound));
    alice.request(start_webcam()).await.unwrap();
    assert_eq!(state_seen(&server).await.webcams.len(), 1);
}
