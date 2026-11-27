//! Présence vocale (F12), « qui parle » (F25) et refus des requêtes
//! vocales hors d'un canal vocal, sur un vrai serveur. Le débit (F26) est
//! vérifié de bout en bout dans `voice_admin.rs`.

mod common;
mod voice_common;

use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, IceCandidateLine, ServerMessage, SessionDescription,
    SpeakingState, UserId, VoiceState,
};
use voice_common::{Member, start};

fn joined(user_id: UserId, channel_id: ChannelId) -> ServerMessage {
    ServerMessage::VoiceJoined {
        user_id,
        channel_id,
    }
}

fn left(user_id: UserId, channel_id: ChannelId) -> ServerMessage {
    ServerMessage::VoiceLeft {
        user_id,
        channel_id,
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
        .request(ClientMessage::JoinVoice { channel_id: lobby })
        .await
        .unwrap();
    assert_eq!(watcher.expect(voice_event).await, joined(alice_id, lobby));

    // Un client arrivé ensuite voit la présence dans `welcome`.
    let late = Member::connect(&server, "carole").await;
    assert_eq!(
        late.connection.welcome().server.voice_states,
        vec![VoiceState {
            user_id: alice_id,
            channel_id: lobby
        }]
    );

    // Rejoindre un autre canal quitte le précédent.
    alice
        .request(ClientMessage::JoinVoice { channel_id: other })
        .await
        .unwrap();
    assert_eq!(watcher.expect(voice_event).await, left(alice_id, lobby));
    assert_eq!(watcher.expect(voice_event).await, joined(alice_id, other));

    alice.request(ClientMessage::LeaveVoice).await.unwrap();
    assert_eq!(watcher.expect(voice_event).await, left(alice_id, other));

    // La déconnexion fait sortir du canal.
    let mut bob = Member::connect(&server, "bob").await;
    let bob_id = bob.user_id;
    bob.request(ClientMessage::JoinVoice { channel_id: lobby })
        .await
        .unwrap();
    assert_eq!(watcher.expect(voice_event).await, joined(bob_id, lobby));
    bob.connection.close().await.unwrap();
    assert_eq!(watcher.expect(voice_event).await, left(bob_id, lobby));
}

#[tokio::test]
async fn only_existing_voice_channels_can_be_joined() {
    let server = start().await;
    let mut alice = Member::connect(&server, "alice").await;
    let text = ClientMessage::JoinVoice {
        channel_id: server.text,
    };
    assert_eq!(alice.request(text).await, Err(ErrorCode::InvalidState));
    let unknown = ClientMessage::JoinVoice {
        channel_id: ChannelId::new(999).unwrap(),
    };
    assert_eq!(alice.request(unknown).await, Err(ErrorCode::NotFound));
}

#[tokio::test]
async fn webrtc_signaling_outside_voice_is_refused() {
    let server = start().await;
    let mut alice = Member::connect(&server, "alice").await;
    let sdp = SessionDescription::new("v=0").unwrap();
    let requests = [
        ClientMessage::SdpOffer { sdp: sdp.clone() },
        ClientMessage::SdpAnswer { sdp: sdp.clone() },
        ClientMessage::IceCandidate {
            candidate: IceCandidateLine::new("candidate:1 1 udp 1 127.0.0.1 9 typ host").unwrap(),
        },
        ClientMessage::SetSpeaking {
            state: SpeakingState::Speaking,
        },
    ];
    for request in requests {
        assert_eq!(alice.request(request).await, Err(ErrorCode::InvalidState));
    }
    // Dans le canal, une réponse sans offre du serveur reste refusée.
    alice
        .request(ClientMessage::JoinVoice {
            channel_id: server.lobby,
        })
        .await
        .unwrap();
    let answer = ClientMessage::SdpAnswer { sdp };
    assert_eq!(alice.request(answer).await, Err(ErrorCode::InvalidState));
}

#[tokio::test]
async fn speaking_changes_are_broadcast() {
    let server = start().await;
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut alice = Member::connect(&server, "alice").await;
    alice
        .request(ClientMessage::JoinVoice {
            channel_id: server.lobby,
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
