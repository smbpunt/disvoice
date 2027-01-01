//! Voice presence (F12), "who speaks" (F25; to whom: `voice_speaking.rs`) and refusal of voice
//! requests outside a voice channel, ICE candidate limit, on a real
//! server. The bitrate (F26) is
//! verified end to end in `voice_admin.rs`.

mod common;
mod voice_common;

use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, IceCandidateLine, ServerMessage, SessionDescription,
    SpeakingState, UserId, VoiceLeaveReason, VoiceState,
};
use voice_common::{Member, Speaker, left, start};

fn joined(user_id: UserId, channel_id: ChannelId) -> ServerMessage {
    ServerMessage::VoiceJoined {
        server_mute: disvoice_protocol::ServerMute::Unmuted,
        user_id,
        channel_id,
        self_voice: disvoice_protocol::SelfVoice::Open,
        speech: disvoice_protocol::SpeechRight::Allowed,
        reason: disvoice_protocol::VoiceJoinReason::Joined,
    }
}

fn voice_event(message: &ServerMessage) -> bool {
    matches!(
        message,
        ServerMessage::VoiceJoined { .. } | ServerMessage::VoiceLeft { .. }
    )
}

#[tokio::test]
async fn presence_is_visible_without_joining_and_departures_are_broadcast() {
    let server = start().await;
    let (lobby, other) = (server.lobby, server.other);
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut alice = Member::connect(&server, "alice").await;
    let alice_id = alice.user_id;

    alice
        .request(ClientMessage::JoinVoice {
            channel_id: lobby,
            self_voice: disvoice_protocol::SelfVoice::Open,
        })
        .await
        .unwrap();
    assert_eq!(watcher.expect(voice_event).await, joined(alice_id, lobby));

    // A client arriving afterwards sees the presence in `welcome`.
    let late = Member::connect(&server, "carole").await;
    assert_eq!(
        late.connection.welcome().server.voice_states,
        vec![VoiceState {
            server_mute: disvoice_protocol::ServerMute::Unmuted,
            user_id: alice_id,
            channel_id: lobby,
            self_voice: disvoice_protocol::SelfVoice::Open,
            speech: disvoice_protocol::SpeechRight::Allowed,
        }]
    );

    // Joining another channel leaves the previous one.
    alice
        .request(ClientMessage::JoinVoice {
            channel_id: other,
            self_voice: disvoice_protocol::SelfVoice::Open,
        })
        .await
        .unwrap();
    assert_eq!(
        watcher.expect(voice_event).await,
        left(alice_id, lobby, VoiceLeaveReason::Left)
    );
    assert_eq!(watcher.expect(voice_event).await, joined(alice_id, other));

    alice.request(ClientMessage::LeaveVoice).await.unwrap();
    assert_eq!(
        watcher.expect(voice_event).await,
        left(alice_id, other, VoiceLeaveReason::Left)
    );

    // Disconnecting makes them leave the channel.
    let mut bob = Member::connect(&server, "bob").await;
    let bob_id = bob.user_id;
    bob.request(ClientMessage::JoinVoice {
        channel_id: lobby,
        self_voice: disvoice_protocol::SelfVoice::Open,
    })
    .await
    .unwrap();
    assert_eq!(watcher.expect(voice_event).await, joined(bob_id, lobby));
    bob.connection.close().await.unwrap();
    assert_eq!(
        watcher.expect(voice_event).await,
        left(bob_id, lobby, VoiceLeaveReason::Disconnected)
    );
}

#[tokio::test]
async fn only_existing_voice_channels_can_be_joined() {
    let server = start().await;
    let mut alice = Member::connect(&server, "alice").await;
    let text = ClientMessage::JoinVoice {
        channel_id: server.text,
        self_voice: disvoice_protocol::SelfVoice::Open,
    };
    assert_eq!(alice.request(text).await, Err(ErrorCode::InvalidState));
    let unknown = ClientMessage::JoinVoice {
        channel_id: ChannelId::new(999).unwrap(),
        self_voice: disvoice_protocol::SelfVoice::Open,
    };
    assert_eq!(alice.request(unknown).await, Err(ErrorCode::NotFound));
}

#[tokio::test]
async fn webrtc_signaling_outside_voice_is_refused() {
    let server = start().await;
    let mut alice = Member::connect(&server, "alice").await;
    let sdp = SessionDescription::new("v=0").unwrap();
    let requests = [
        ClientMessage::SdpOffer {
            session: disvoice_protocol::OfferSession::Voice,
            sdp: sdp.clone(),
        },
        ClientMessage::SdpAnswer {
            session: disvoice_protocol::MediaSession::Voice,
            sdp: sdp.clone(),
        },
        ClientMessage::IceCandidate {
            session: disvoice_protocol::MediaSession::Voice,
            candidate: IceCandidateLine::new("candidate:1 1 udp 1 127.0.0.1 9 typ host").unwrap(),
        },
        ClientMessage::SetSpeaking {
            state: SpeakingState::Speaking,
        },
    ];
    for request in requests {
        assert_eq!(alice.request(request).await, Err(ErrorCode::InvalidState));
    }
    // In the channel, an answer without a server offer stays refused.
    alice
        .request(ClientMessage::JoinVoice {
            channel_id: server.lobby,
            self_voice: disvoice_protocol::SelfVoice::Open,
        })
        .await
        .unwrap();
    let answer = ClientMessage::SdpAnswer {
        session: disvoice_protocol::MediaSession::Voice,
        sdp,
    };
    assert_eq!(alice.request(answer).await, Err(ErrorCode::InvalidState));
}

#[tokio::test]
async fn speaking_changes_are_told_to_those_present() {
    let server = start().await;
    let mut watcher = Member::connect(&server, "temoin").await;
    let enter = ClientMessage::JoinVoice {
        channel_id: server.lobby,
        self_voice: disvoice_protocol::SelfVoice::Open,
    };
    watcher.request(enter).await.unwrap();
    let mut alice = Member::connect(&server, "alice").await;
    alice
        .request(ClientMessage::JoinVoice {
            channel_id: server.lobby,
            self_voice: disvoice_protocol::SelfVoice::Open,
        })
        .await
        .unwrap();
    for state in [SpeakingState::Speaking, SpeakingState::Silent] {
        alice
            .request(ClientMessage::SetSpeaking { state })
            .await
            .unwrap();
        let changed = watcher
            .expect(|message| matches!(message, ServerMessage::SpeakingChanged { .. }))
            .await;
        assert_eq!(
            changed,
            ServerMessage::SpeakingChanged {
                user_id: alice.user_id,
                channel_id: server.lobby,
                state
            }
        );
    }
}

/// A client in voice sends at most 16 ICE candidates per session; an
/// unreadable line is refused without counting.
#[tokio::test]
async fn ice_candidates_are_validated_and_bounded() {
    let server = start().await;
    let mut alice = Speaker::join(&server, "alice", server.lobby).await;
    let candidate = |port: u16| ClientMessage::IceCandidate {
        session: disvoice_protocol::MediaSession::Voice,
        candidate: IceCandidateLine::new(format!(
            "a=candidate:{port} 1 udp 2130706431 127.0.0.1 {port} typ host"
        ))
        .unwrap(),
    };
    let garbage = ClientMessage::IceCandidate {
        session: disvoice_protocol::MediaSession::Voice,
        candidate: IceCandidateLine::new("n'importe quoi").unwrap(),
    };
    assert_eq!(
        alice.member.request(garbage).await,
        Err(ErrorCode::MalformedMessage)
    );
    for port in 0..16 {
        alice
            .member
            .request(candidate(40_000 + port))
            .await
            .unwrap();
    }
    assert_eq!(
        alice.member.request(candidate(40_016)).await,
        Err(ErrorCode::InvalidState)
    );
}
