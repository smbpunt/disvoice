//! Each departure from a voice channel stops both videos, share and webcam,
//! which never come back by themselves (F124, F476), on a real server.

mod common;
mod video_common;
mod voice_common;

use common::Client;
use disvoice_protocol::{
    BanDuration, ChannelAudience, ChannelId, ClientMessage, ServerMessage, SharePolicy,
    ShareStopReason, UserId, VideoEvent, VoiceLeaveReason,
};
use video_common::{
    received, seated, server_and_admin, share_stopped, start_share, start_webcam, state_seen,
    webcam_stopped,
};
use voice_common::{Member, VoiceServer, join, left, start_with_admin};

/// Member of the lobby who sends both videos.
async fn filmed(server: &VoiceServer, nickname: &str) -> Member {
    let mut member = seated(server, nickname, server.lobby).await;
    film(&mut member).await;
    member
}

async fn film(member: &mut Member) {
    member.request(start_share()).await.unwrap();
    member.request(start_webcam()).await.unwrap();
}

/// The two videos of `user` stop in `channel`, before their departure for
/// `reason`, as `witness` receives it; then nobody sends anything.
async fn assert_all_stopped(
    server: &VoiceServer,
    witness: &mut Member,
    (user, channel): (UserId, ChannelId),
    reason: VoiceLeaveReason,
) {
    let mut seen = received(witness).await;
    seen.retain(|message| {
        matches!(
            message,
            ServerMessage::ShareStopped { .. }
                | ServerMessage::Video(VideoEvent::WebcamStopped { .. })
                | ServerMessage::VoiceLeft { .. }
        )
    });
    let expected = [
        share_stopped(user, channel, ShareStopReason::LeftVoice),
        webcam_stopped(user, channel, ShareStopReason::LeftVoice),
        left(user, channel, reason),
    ];
    assert_eq!(seen, expected, "{reason:?}");
    assert_nothing_on(server).await;
}

/// Order of an admin on this user, with another channel to use.
type Order = fn(UserId, ChannelId) -> ClientMessage;

async fn assert_nothing_on(server: &VoiceServer) {
    let state = state_seen(server).await;
    assert!(state.webcams.is_empty(), "{:?}", state.webcams);
    assert!(state.shares.is_empty(), "{:?}", state.shares);
}

/// F476: leaving the channel, or joining another one.
#[tokio::test]
async fn leaving_or_changing_channel_stops_both_videos() {
    let (server, mut witness) = server_and_admin(SharePolicy::Everyone).await;
    let (lobby, other) = (server.lobby, server.other);
    let mut alice = filmed(&server, "alice").await;
    let seat = (alice.user_id, lobby);
    received(&mut witness).await;
    alice.request(ClientMessage::LeaveVoice).await.unwrap();
    assert_all_stopped(&server, &mut witness, seat, VoiceLeaveReason::Left).await;

    alice.request(join(lobby)).await.unwrap();
    film(&mut alice).await;
    received(&mut witness).await;
    alice.request(join(other)).await.unwrap();
    assert_all_stopped(&server, &mut witness, seat, VoiceLeaveReason::Left).await;
}

/// F476: moved, removed, kicked or banned by an admin.
#[tokio::test]
async fn the_orders_of_an_admin_stop_both_videos() {
    let (server, mut admin) = server_and_admin(SharePolicy::Everyone).await;
    let mut witness = Member::connect(&server, "temoin").await;
    let (lobby, other) = (server.lobby, server.other);
    let orders: [(VoiceLeaveReason, Order); 4] = [
        (VoiceLeaveReason::Moved, |user_id, channel_id| {
            ClientMessage::MoveVoice {
                user_id,
                channel_id,
            }
        }),
        (VoiceLeaveReason::Removed, |user_id, _| {
            ClientMessage::RemoveFromVoice { user_id }
        }),
        (VoiceLeaveReason::Kicked, |user_id, _| ClientMessage::Kick {
            user_id,
        }),
        (VoiceLeaveReason::Banned, |user_id, _| ClientMessage::Ban {
            user_id,
            duration: BanDuration::Permanent,
        }),
    ];
    for (index, (reason, order)) in orders.into_iter().enumerate() {
        let target = filmed(&server, &format!("cible{index}")).await;
        received(&mut witness).await;
        admin.request(order(target.user_id, other)).await.unwrap();
        let seat = (target.user_id, lobby);
        assert_all_stopped(&server, &mut witness, seat, reason).await;
    }
}

/// F476: disconnected, or connected from another computer; back in voice,
/// nothing is on again.
#[tokio::test]
async fn a_lost_or_replaced_connection_stops_both_videos() {
    let (server, mut witness) = server_and_admin(SharePolicy::Everyone).await;
    let lobby = server.lobby;
    let mut alice = filmed(&server, "alice").await;
    let seat = (alice.user_id, lobby);
    received(&mut witness).await;
    let mut twin = Member::connect_as(&server, alice.client.twin(), "alice").await;
    assert_all_stopped(&server, &mut witness, seat, VoiceLeaveReason::Disconnected).await;
    // The former computer has no say any more.
    let _ = alice.connection.send(start_webcam()).await;
    twin.request(join(lobby)).await.unwrap();
    assert_nothing_on(&server).await;

    film(&mut twin).await;
    received(&mut witness).await;
    let client = twin.client.twin();
    twin.connection.close().await.unwrap();
    assert_all_stopped(&server, &mut witness, seat, VoiceLeaveReason::Disconnected).await;
    let mut back = Member::connect_as(&server, client, "alice").await;
    assert!(back.connection.welcome().server.webcams.is_empty());
    back.request(join(lobby)).await.unwrap();
    assert_nothing_on(&server).await;
}

/// F476: the channel becomes reserved, or is deleted. Its videos end with it
/// for whoever does not see it any more: the layout says it.
#[tokio::test]
async fn a_lost_channel_stops_both_videos() {
    let (server, mut admin) = server_and_admin(SharePolicy::Everyone).await;
    let lobby = server.lobby;
    let mut alice = filmed(&server, "alice").await;
    let seat = (alice.user_id, lobby);
    received(&mut admin).await;
    received(&mut alice).await;
    let reserve = ClientMessage::SetChannelAudience {
        channel_id: lobby,
        audience: ChannelAudience::Admins,
    };
    admin.connection.send(reserve).await.unwrap();
    assert_all_stopped(&server, &mut admin, seat, VoiceLeaveReason::Restricted).await;
    let seen = received(&mut alice).await;
    let gone = left(alice.user_id, lobby, VoiceLeaveReason::Restricted);
    assert!(seen.contains(&gone), "{seen:?}");

    alice.request(join(server.other)).await.unwrap();
    film(&mut alice).await;
    let delete = ClientMessage::DeleteChannel {
        channel_id: server.other,
    };
    admin.request(delete).await.unwrap();
    let gone = left(alice.user_id, server.other, VoiceLeaveReason::Deleted);
    alice.expect(|message| *message == gone).await;
    assert_nothing_on(&server).await;
}

/// F476: a webcam does not come back after the server restarts either.
#[tokio::test]
async fn no_video_comes_back_with_the_server() {
    let chief = Client::new();
    let server = start_with_admin(&chief).await;
    let alice = filmed(&server, "alice").await;
    let server = server.restart(&chief).await;
    let mut alice = Member::connect_as(&server, alice.client, "alice").await;
    alice.request(join(server.lobby)).await.unwrap();
    assert_nothing_on(&server).await;
}
