//! Screen shares announced on a real server, without media (F118 to F120,
//! F124): 4th share refused, channel right, stop by an admin, stop at
//! departure from voice and at change of right, viewers, "screen"
//! session refused to whoever neither shares nor watches. The media of the
//! "screen" session: `screen_relay.rs`.

mod common;
mod voice_common;

use common::Client;
use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, IceCandidateLine, MediaSession, OfferSession,
    OfferedTracks, ServerMessage, SessionDescription, ShareAudio, ShareEnd, SharePolicy,
    ShareSource, ShareStopReason, UserId,
};
use voice_common::{Member, VoiceServer, full_view, set_views, start_with_admin};

fn start_share() -> ClientMessage {
    ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: ShareAudio::WithAudio,
    }
}

fn stopped(user_id: UserId, channel_id: ChannelId, reason: ShareStopReason) -> ServerMessage {
    ServerMessage::ShareStopped {
        user_id,
        channel_id,
        reason,
    }
}

async fn start_with_connected_admin() -> (VoiceServer, Member) {
    let client = Client::new();
    let server = start_with_admin(&client).await;
    let admin = Member::connect_as(&server, client, "chef").await;
    (server, admin)
}

/// Member connected and seated in `channel`, without WebRTC session.
async fn seated(server: &VoiceServer, nickname: &str, channel: ChannelId) -> Member {
    let mut member = Member::connect(server, nickname).await;
    member
        .request(ClientMessage::JoinVoice {
            channel_id: channel,
            self_voice: disvoice_protocol::SelfVoice::Open,
        })
        .await
        .unwrap();
    member
}

/// F118, F120: at most 3 shares per channel, only one per user,
/// outside voice refused; ongoing shares are in the welcome, and
/// announced to those who see the channel.
#[tokio::test]
async fn fourth_share_is_refused_and_shares_are_announced() {
    let (server, _admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut sharers = Vec::new();
    for nickname in ["un", "deux", "trois"] {
        let mut member = seated(&server, nickname, lobby).await;
        member.request(start_share()).await.unwrap();
        sharers.push(member);
    }
    let started = watcher
        .expect(|message| matches!(message, ServerMessage::ShareStarted { .. }))
        .await;
    assert!(matches!(
        started,
        ServerMessage::ShareStarted { share } if share.channel_id == lobby
            && share.source == ShareSource::Screen
            && share.audio == ShareAudio::WithAudio
    ));
    let mut fourth = seated(&server, "quatre", lobby).await;
    assert_eq!(
        fourth.request(start_share()).await,
        Err(ErrorCode::ShareLimitReached)
    );
    assert_eq!(
        sharers[0].request(start_share()).await,
        Err(ErrorCode::InvalidState)
    );
    let mut outside = Member::connect(&server, "dehors").await;
    assert_eq!(
        outside.request(start_share()).await,
        Err(ErrorCode::InvalidState)
    );
    let newcomer = Member::connect(&server, "arrivant").await;
    assert_eq!(newcomer.connection.welcome().server.shares.len(), 3);
}

/// F119: channel right; a live change stops the shares that
/// are no longer allowed, after the new layout.
#[tokio::test]
async fn channel_right_is_enforced_and_its_change_stops_shares() {
    let (server, mut admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    admin
        .request(ClientMessage::JoinVoice {
            channel_id: lobby,
            self_voice: disvoice_protocol::SelfVoice::Open,
        })
        .await
        .unwrap();
    let mut alice = seated(&server, "alice", lobby).await;
    let alice_id = alice.user_id;
    alice.request(start_share()).await.unwrap();

    admin
        .connection
        .set_channel_share(lobby, SharePolicy::Admins)
        .await
        .unwrap();
    let layout = alice
        .expect(|message| matches!(message, ServerMessage::LayoutChanged { .. }))
        .await;
    assert!(matches!(layout, ServerMessage::LayoutChanged { .. }));
    let not_allowed = stopped(alice_id, lobby, ShareStopReason::NotAllowed);
    alice.expect(|message| *message == not_allowed).await;
    assert_eq!(
        alice.request(start_share()).await,
        Err(ErrorCode::Forbidden)
    );
    admin.request(start_share()).await.unwrap();

    admin
        .connection
        .set_channel_share(lobby, SharePolicy::Nobody)
        .await
        .unwrap();
    let admin_stopped = stopped(admin.user_id, lobby, ShareStopReason::NotAllowed);
    alice.expect(|message| *message == admin_stopped).await;
    assert_eq!(
        admin.request(start_share()).await,
        Err(ErrorCode::Forbidden)
    );
}

/// F119: the sharing right is set only on a voice channel that
/// exists.
#[tokio::test]
async fn share_right_is_refused_on_a_text_or_unknown_channel() {
    let (server, mut admin) = start_with_connected_admin().await;
    let share_right = |channel_id| ClientMessage::SetChannelShare {
        channel_id,
        share: SharePolicy::Admins,
    };
    assert_eq!(
        admin.request(share_right(server.text)).await,
        Err(ErrorCode::InvalidState),
        "a text channel does not share"
    );
    assert_eq!(
        admin
            .request(share_right(ChannelId::new(999).unwrap()))
            .await,
        Err(ErrorCode::NotFound)
    );
}

/// F124: stop by the sharer or by an admin, never by another
/// member; stop at departure from voice, at move and at disconnection.
#[tokio::test]
async fn shares_stop_by_their_owner_an_admin_or_leaving_voice() {
    let (server, mut admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut alice = seated(&server, "alice", lobby).await;
    let mut bob = seated(&server, "bob", lobby).await;
    let (alice_id, bob_id) = (alice.user_id, bob.user_id);

    alice.request(start_share()).await.unwrap();
    let stop_alice = ClientMessage::StopShare {
        user_id: alice_id,
        reason: ShareEnd::Requested,
    };
    assert_eq!(
        bob.request(stop_alice.clone()).await,
        Err(ErrorCode::Forbidden)
    );
    admin.request(stop_alice.clone()).await.unwrap();
    let by_admin = stopped(alice_id, lobby, ShareStopReason::StoppedByAdmin);
    watcher.expect(|message| *message == by_admin).await;
    assert_eq!(
        admin.request(stop_alice.clone()).await,
        Err(ErrorCode::NotFound)
    );

    alice.request(start_share()).await.unwrap();
    alice.request(stop_alice).await.unwrap();
    let by_owner = stopped(alice_id, lobby, ShareStopReason::Stopped);
    watcher.expect(|message| *message == by_owner).await;

    alice.request(start_share()).await.unwrap();
    alice.request(ClientMessage::LeaveVoice).await.unwrap();
    let left = stopped(alice_id, lobby, ShareStopReason::LeftVoice);
    watcher.expect(|message| *message == left).await;

    bob.request(start_share()).await.unwrap();
    let order = ClientMessage::MoveVoice {
        user_id: bob_id,
        channel_id: server.other,
    };
    admin.request(order).await.unwrap();
    let moved = stopped(bob_id, lobby, ShareStopReason::LeftVoice);
    watcher.expect(|message| *message == moved).await;

    bob.request(start_share()).await.unwrap();
    bob.connection.close().await.unwrap();
    let gone = stopped(bob_id, server.other, ShareStopReason::LeftVoice);
    watcher.expect(|message| *message == gone).await;
}

/// F555: a shared window that closes is told to everyone with its reason. It is
/// believed from the client of the sharer alone, and for a window alone: the
/// share stops all the same, with the reason the server knows.
#[tokio::test]
async fn a_closed_window_is_told_and_only_its_sharer_is_believed() {
    let (server, mut admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut alice = seated(&server, "alice", lobby).await;
    let mut bob = seated(&server, "bob", lobby).await;
    let alice_id = alice.user_id;
    let window = ClientMessage::StartShare {
        source: ShareSource::Window,
        audio: ShareAudio::Silent,
    };
    let closed = ClientMessage::StopShare {
        user_id: alice_id,
        reason: ShareEnd::SourceClosed,
    };

    alice.request(window.clone()).await.unwrap();
    assert_eq!(bob.request(closed.clone()).await, Err(ErrorCode::Forbidden));
    alice.request(closed.clone()).await.unwrap();
    let told = stopped(alice_id, lobby, ShareStopReason::SourceClosed);
    for member in [&mut watcher, &mut bob, &mut alice] {
        member.expect(|message| *message == told).await;
    }

    alice.request(window).await.unwrap();
    admin.request(closed.clone()).await.unwrap();
    let by_admin = stopped(alice_id, lobby, ShareStopReason::StoppedByAdmin);
    watcher.expect(|message| *message == by_admin).await;

    alice.request(start_share()).await.unwrap();
    alice.request(closed).await.unwrap();
    let screen = stopped(alice_id, lobby, ShareStopReason::Stopped);
    watcher.expect(|message| *message == screen).await;
}

/// Offer of a "screen" session without any track.
fn empty_screen_offer() -> ClientMessage {
    let tracks = OfferedTracks::new(Vec::new()).unwrap();
    ClientMessage::SdpOffer {
        session: OfferSession::Screen { tracks },
        sdp: SessionDescription::new("v=0\r\n").unwrap(),
    }
}

/// F120: one watches a share of their channel, not their own; a share
/// absent from it is ignored without refusal. Whoever watches nothing (and
/// does not share) cannot open a "screen" session; the server never makes an
/// offer there, an answer is therefore out of state.
#[tokio::test]
async fn spectators_watch_shares_of_their_channel() {
    let (server, _admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut alice = seated(&server, "alice", lobby).await;
    let mut bob = seated(&server, "bob", lobby).await;
    let mut carol = seated(&server, "carol", server.other).await;
    alice.request(start_share()).await.unwrap();
    let watch = |user_id| set_views(&[full_view(user_id)]);
    assert_eq!(bob.request(watch(alice.user_id)).await, Ok(()));
    // Watching opens the "screen" session: the offer is read, and empty.
    assert_eq!(
        bob.request(empty_screen_offer()).await,
        Err(ErrorCode::MalformedMessage)
    );
    assert_eq!(carol.request(watch(alice.user_id)).await, Ok(()));
    assert_eq!(
        carol.request(empty_screen_offer()).await,
        Err(ErrorCode::InvalidState),
        "a share of another channel is not watched"
    );
    assert_eq!(
        alice.request(watch(alice.user_id)).await,
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(bob.request(watch(carol.user_id)).await, Ok(()));
    assert_eq!(
        bob.request(empty_screen_offer()).await,
        Err(ErrorCode::InvalidState),
        "the previous share is not watched any more"
    );
    assert_eq!(bob.request(set_views(&[])).await, Ok(()));
    assert_eq!(
        bob.request(empty_screen_offer()).await,
        Err(ErrorCode::InvalidState)
    );
    let answer = ClientMessage::SdpAnswer {
        session: MediaSession::Screen,
        sdp: SessionDescription::new("v=0\r\n").unwrap(),
    };
    assert_eq!(bob.request(answer).await, Err(ErrorCode::InvalidState));
    let candidate = ClientMessage::IceCandidate {
        session: MediaSession::Screen,
        candidate: IceCandidateLine::new("candidate:1 1 udp 1 127.0.0.1 9 typ host").unwrap(),
    };
    assert_eq!(bob.request(candidate).await, Err(ErrorCode::InvalidState));
}

/// F119: demoted, an admin who shares in an "admins" channel sees
/// their share stopped (`not_allowed`).
#[tokio::test]
async fn a_demoted_sharer_loses_a_share_reserved_to_admins() {
    let (server, mut admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut alice = seated(&server, "alice", lobby).await;
    let alice_id = alice.user_id;
    admin
        .connection
        .set_role(alice_id, Role::Admin)
        .await
        .unwrap();
    admin
        .connection
        .set_channel_share(lobby, SharePolicy::Admins)
        .await
        .unwrap();
    alice.request(start_share()).await.unwrap();
    admin
        .connection
        .set_role(alice_id, Role::Member)
        .await
        .unwrap();
    let not_allowed = stopped(alice_id, lobby, ShareStopReason::NotAllowed);
    watcher.expect(|message| *message == not_allowed).await;
    assert_eq!(
        alice.request(start_share()).await,
        Err(ErrorCode::Forbidden)
    );
}
