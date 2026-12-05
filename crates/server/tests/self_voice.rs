//! État micro/casque choisi par chacun (F140) sur un vrai serveur : connu
//! dès l'arrivée, suivi en direct, oublié à la sortie, refusé hors du
//! vocal, filtré comme les présences et repris par `view_refreshed`.

mod common;
mod voice_common;

use common::Client;
use disvoice_protocol::{
    ChannelAudience, ClientMessage, ErrorCode, Role, SelfVoice, ServerMessage, VoiceJoinReason,
};
use voice_common::{Member, start, start_with_admin};

fn join(channel_id: disvoice_protocol::ChannelId, self_voice: SelfVoice) -> ClientMessage {
    ClientMessage::JoinVoice {
        channel_id,
        self_voice,
    }
}

fn set(state: SelfVoice) -> ClientMessage {
    ClientMessage::SetSelfVoice { state }
}

fn is_self_voice(message: &ServerMessage) -> bool {
    matches!(message, ServerMessage::SelfVoiceChanged { .. })
}

/// `join_voice` porte l'état, diffusé dans `voice_joined` et l'instantané ;
/// `set_self_voice` le change (`self_voice_changed`), un état inchangé
/// n'annonce rien ; sorti du vocal, l'état est oublié.
#[tokio::test]
async fn self_voice_is_known_on_arrival_and_followed_live() {
    let server = start().await;
    let lobby = server.lobby;
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut alice = Member::connect(&server, "alice").await;
    let alice_id = alice.user_id;

    alice.request(join(lobby, SelfVoice::Muted)).await.unwrap();
    let joined = watcher
        .expect(|message| matches!(message, ServerMessage::VoiceJoined { .. }))
        .await;
    assert_eq!(
        joined,
        ServerMessage::VoiceJoined {
            user_id: alice_id,
            channel_id: lobby,
            server_mute: disvoice_protocol::ServerMute::Unmuted,
            self_voice: SelfVoice::Muted,
            reason: VoiceJoinReason::Joined,
        }
    );
    let late = Member::connect(&server, "carole").await;
    let states = &late.connection.welcome().server.voice_states;
    assert_eq!(states.len(), 1);
    assert_eq!(states[0].self_voice, SelfVoice::Muted);

    for state in [SelfVoice::Deafened, SelfVoice::Deafened, SelfVoice::Open] {
        alice.request(set(state)).await.unwrap();
    }
    for state in [SelfVoice::Deafened, SelfVoice::Open] {
        let changed = watcher.expect(is_self_voice).await;
        assert_eq!(
            changed,
            ServerMessage::SelfVoiceChanged {
                user_id: alice_id,
                channel_id: lobby,
                state,
            },
            "le second « deafened » n'est pas annoncé"
        );
    }

    alice.request(set(SelfVoice::Muted)).await.unwrap();
    alice.request(ClientMessage::LeaveVoice).await.unwrap();
    alice.request(join(lobby, SelfVoice::Open)).await.unwrap();
    let rejoined = watcher
        .expect(|message| {
            matches!(message, ServerMessage::VoiceJoined { user_id, .. } if *user_id == alice_id)
        })
        .await;
    assert!(
        matches!(
            rejoined,
            ServerMessage::VoiceJoined {
                self_voice: SelfVoice::Open,
                ..
            }
        ),
        "{rejoined:?}"
    );
}

/// `set_self_voice` hors du vocal : `invalid_state`, avant d'y entrer
/// comme après en être sorti.
#[tokio::test]
async fn set_self_voice_outside_voice_is_refused() {
    let server = start().await;
    let mut alice = Member::connect(&server, "alice").await;
    let refused = Err(ErrorCode::InvalidState);
    assert_eq!(alice.request(set(SelfVoice::Muted)).await, refused);
    alice
        .request(join(server.lobby, SelfVoice::Open))
        .await
        .unwrap();
    assert_eq!(alice.request(set(SelfVoice::Muted)).await, Ok(()));
    alice.request(ClientMessage::LeaveVoice).await.unwrap();
    assert_eq!(alice.request(set(SelfVoice::Deafened)).await, refused);
}

/// L'état d'un canal réservé ne parvient pas à un membre ; promu, celui-ci
/// le reçoit dans `view_refreshed`.
#[tokio::test]
async fn self_voice_follows_channel_visibility() {
    let chief_client = Client::new();
    let server = start_with_admin(&chief_client).await;
    let (lobby, reserved) = (server.lobby, server.other);
    let mut chief = Member::connect_as(&server, chief_client, "chef").await;
    chief
        .connection
        .set_channel_audience(reserved, ChannelAudience::Admins)
        .await
        .unwrap();
    let mut bob = Member::connect(&server, "bob").await;
    let bob_id = bob.user_id;

    chief
        .request(join(reserved, SelfVoice::Open))
        .await
        .unwrap();
    chief.request(set(SelfVoice::Deafened)).await.unwrap();
    // Témoin : le premier état reçu par bob vient du salon public.
    chief.request(join(lobby, SelfVoice::Open)).await.unwrap();
    chief.request(set(SelfVoice::Muted)).await.unwrap();
    let first = bob.expect(is_self_voice).await;
    assert!(
        matches!(first, ServerMessage::SelfVoiceChanged { channel_id, state: SelfVoice::Muted, .. }
            if channel_id == lobby),
        "{first:?}"
    );

    chief
        .request(join(reserved, SelfVoice::Deafened))
        .await
        .unwrap();
    chief
        .connection
        .set_role(bob_id, Role::Admin)
        .await
        .unwrap();
    let refreshed = bob
        .expect(|message| matches!(message, ServerMessage::ViewRefreshed { .. }))
        .await;
    let ServerMessage::ViewRefreshed { server: view } = refreshed else {
        unreachable!("filtré par expect")
    };
    let seat = view
        .voice_states
        .iter()
        .find(|state| state.user_id == chief.user_id)
        .expect("présence du chef dans le canal réservé");
    assert_eq!(
        (seat.channel_id, seat.self_voice),
        (reserved, SelfVoice::Deafened)
    );
}
