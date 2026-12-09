//! Modération vocale sur un vrai serveur (F108 à F111) : un coupé n'est
//! plus entendu, y compris après reconnexion et redémarrage du serveur ;
//! déplacement vers un canal réservé puis départ ; sortie du vocal ; refus
//! d'un membre ; coupure d'un admin et d'un utilisateur hors ligne ; cibles
//! impossibles.

mod common;
mod voice_common;

use std::time::Duration;

use common::Client;
use disvoice_protocol::{
    ChannelAudience, ChannelId, ClientMessage, ErrorCode, MessageBody, Role, ServerMessage,
    ServerMute, SpeakingState, UserId,
};
use voice_common::{Member, Speaker, VoiceServer, converse, start_with_admin};

/// Écoute laissée à un auditeur pour constater qu'il n'entend plus rien.
const SILENCE: Duration = Duration::from_millis(1500);

/// Temps laissé aux trames déjà relayées pour arriver.
const IN_FLIGHT: Duration = Duration::from_millis(300);

async fn start_with_connected_admin() -> (VoiceServer, Client, Member) {
    let client = Client::new();
    let server = start_with_admin(&client).await;
    let admin = Member::connect_as(&server, client.twin(), "chef").await;
    (server, client, admin)
}

fn mute(user_id: UserId, state: ServerMute) -> ClientMessage {
    ClientMessage::ServerMute { user_id, state }
}

/// Alice et bob parlent pendant `SILENCE` ; rend ce que bob a reçu d'alice.
/// Les trames déjà en route au début sont d'abord écoulées.
async fn frames_heard_from(alice: &mut Speaker, bob: &mut Speaker) -> usize {
    let alice_id = alice.member.user_id;
    for listening in [IN_FLIGHT, SILENCE] {
        bob.received.clear();
        tokio::join!(
            alice.run_until(listening, |_| false),
            bob.run_until(listening, |_| false),
        );
    }
    bob.received.get(&alice_id).copied().unwrap_or(0)
}

/// F108, F109 : la coupure est faite par le serveur, annoncée à tous, et
/// survit à une reconnexion et à un redémarrage ; la cible ne la lève pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn muted_user_is_not_heard_even_after_reconnection_and_restart() {
    let (server, admin_client, mut admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let alice_client = Client::new();
    let mut alice = Speaker::join_as(&server, alice_client.twin(), "alice", lobby).await;
    let mut bob = Speaker::join(&server, "bob", lobby).await;
    let mut watcher = Member::connect(&server, "temoin").await;
    converse(&mut bob, &mut alice).await;
    let alice_id = alice.member.user_id;

    admin
        .request(mute(alice_id, ServerMute::Muted))
        .await
        .unwrap();
    let changed = ServerMessage::ServerMuteChanged {
        user_id: alice_id,
        state: ServerMute::Muted,
    };
    watcher.expect(|message| *message == changed).await;
    assert_eq!(frames_heard_from(&mut alice, &mut bob).await, 0);
    // La cible ne lève pas sa coupure, ni un membre celle d'un autre.
    let lift = alice
        .member
        .request(mute(alice_id, ServerMute::Unmuted))
        .await;
    assert_eq!(lift, Err(ErrorCode::Forbidden));

    // Reconnexion : toujours coupée, annoncée à l'arrivée.
    alice.session.close().await;
    alice.member.connection.close().await.unwrap();
    let mut alice = Speaker::join_as(&server, alice_client.twin(), "alice", lobby).await;
    let joined = watcher
        .expect(|message| matches!(message, ServerMessage::VoiceJoined { user_id, .. } if *user_id == alice_id))
        .await;
    assert!(matches!(
        joined,
        ServerMessage::VoiceJoined {
            server_mute: ServerMute::Muted,
            ..
        }
    ));
    assert_eq!(frames_heard_from(&mut alice, &mut bob).await, 0);
    alice.session.close().await;
    bob.session.close().await;
    drop((admin, watcher));

    // Redémarrage du serveur : la coupure est relue en base.
    let server = server.restart(&admin_client).await;
    let mut alice = Speaker::join_as(&server, alice_client.twin(), "alice", lobby).await;
    alice.run_until(IN_FLIGHT, |_| false).await;
    let mut bob = Speaker::join(&server, "bob2", lobby).await;
    let seen = &bob.member.connection.welcome().server.voice_states;
    assert!(
        seen.iter()
            .any(|state| state.user_id == alice_id && state.server_mute == ServerMute::Muted),
        "{seen:?}"
    );
    assert_eq!(frames_heard_from(&mut alice, &mut bob).await, 0);

    // Un admin la lève : alice est de nouveau entendue.
    let mut admin = Member::connect_as(&server, admin_client.twin(), "chef").await;
    admin
        .request(mute(alice_id, ServerMute::Unmuted))
        .await
        .unwrap();
    converse(&mut bob, &mut alice).await;
}

/// F110 : un membre déplacé dans un canal réservé le voit et y parle, sans
/// son chat ; il le perd en le quittant et ne peut pas y revenir seul.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn member_moved_into_a_reserved_channel_is_a_guest_until_leaving() {
    let (server, admin_client, mut admin) = start_with_connected_admin().await;
    let (lobby, reserved) = (server.lobby, server.other);
    admin
        .connection
        .set_channel_audience(reserved, ChannelAudience::Admins)
        .await
        .unwrap();
    drop(admin);
    let mut alice = Speaker::join(&server, "alice", lobby).await;
    let alice_id = alice.member.user_id;
    let mut boss = Speaker::join_as(&server, admin_client.twin(), "chef", reserved).await;
    boss.settle().await;

    // Envoyé sans attendre l'`ack` : la boucle de `converse` garde la
    // signalisation du chef, qu'une attente de réponse jetterait.
    let order = ClientMessage::MoveVoice {
        user_id: alice_id,
        channel_id: reserved,
    };
    boss.member.connection.send(order).await.unwrap();
    let moved = ServerMessage::VoiceMoved {
        channel_id: reserved,
    };
    alice.member.expect(|message| *message == moved).await;
    let joined = alice
        .member
        .expect(|message| {
            matches!(
                message,
                ServerMessage::VoiceJoined { .. } | ServerMessage::ViewRefreshed { .. }
            )
        })
        .await;
    assert!(
        matches!(joined, ServerMessage::VoiceJoined { user_id, channel_id, .. }
            if user_id == alice_id && channel_id == reserved),
        "l'invité reçoit son arrivée dans le canal réservé : {joined:?}"
    );
    let refreshed = alice
        .member
        .expect(|message| matches!(message, ServerMessage::ViewRefreshed { .. }))
        .await;
    let ServerMessage::ViewRefreshed { server: view } = refreshed else {
        unreachable!()
    };
    assert!(view.channels.iter().any(|channel| channel.id == reserved));
    alice.reopen().await;
    converse(&mut alice, &mut boss).await;

    // Pas de chat pour l'invité : refusé, et rien ne lui parvient.
    let text = MessageBody::new("réservé").unwrap();
    let refused = alice
        .member
        .request(ClientMessage::SendMessage {
            channel_id: reserved,
            body: text.clone(),
            reply_to: None,
        })
        .await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    boss.member
        .request(ClientMessage::SendMessage {
            channel_id: reserved,
            body: text,
            reply_to: None,
        })
        .await
        .unwrap();

    // En partant, il perd le canal, et ne peut pas y revenir seul.
    alice
        .member
        .request(ClientMessage::LeaveVoice)
        .await
        .unwrap();
    let layout = alice
        .member
        .expect(|message| {
            assert!(
                !matches!(message, ServerMessage::MessageCreated { .. }),
                "message du chat réservé reçu par l'invité"
            );
            matches!(message, ServerMessage::LayoutChanged { .. })
        })
        .await;
    let ServerMessage::LayoutChanged { channels, .. } = layout else {
        unreachable!()
    };
    assert!(!channels.iter().any(|channel| channel.id == reserved));
    let back = alice
        .member
        .request(ClientMessage::JoinVoice {
            channel_id: reserved,
            self_voice: disvoice_protocol::SelfVoice::Open,
        })
        .await;
    assert_eq!(back, Err(ErrorCode::NotFound));
}

/// F111 : sorti du vocal, l'utilisateur reste connecté ; un membre ne
/// modère pas, et les cibles impossibles sont refusées.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn removal_keeps_the_user_connected_and_members_are_refused() {
    let (server, _admin_client, mut admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut bob = Member::connect(&server, "bob").await;
    let bob_id = bob.user_id;
    bob.request(ClientMessage::JoinVoice {
        channel_id: lobby,
        self_voice: disvoice_protocol::SelfVoice::Open,
    })
    .await
    .unwrap();
    let mut carol = Member::connect(&server, "carol").await;

    for order in [
        mute(bob_id, ServerMute::Muted),
        ClientMessage::MoveVoice {
            user_id: bob_id,
            channel_id: server.other,
        },
        ClientMessage::RemoveFromVoice { user_id: bob_id },
    ] {
        assert_eq!(carol.request(order).await, Err(ErrorCode::Forbidden));
    }
    let to_text = ClientMessage::MoveVoice {
        user_id: bob_id,
        channel_id: server.text,
    };
    assert_eq!(admin.request(to_text).await, Err(ErrorCode::InvalidState));
    let absent = ClientMessage::RemoveFromVoice {
        user_id: carol.user_id,
    };
    assert_eq!(admin.request(absent).await, Err(ErrorCode::InvalidState));

    admin
        .request(ClientMessage::RemoveFromVoice { user_id: bob_id })
        .await
        .unwrap();
    let left = ServerMessage::VoiceLeft {
        user_id: bob_id,
        channel_id: lobby,
        reason: disvoice_protocol::VoiceLeaveReason::Removed,
    };
    bob.expect(|message| *message == left).await;
    carol.expect(|message| *message == left).await;
    let still = bob
        .request(ClientMessage::FetchHistory {
            channel_id: lobby,
            anchor: disvoice_protocol::HistoryAnchor::Latest,
        })
        .await;
    assert_eq!(still, Ok(()), "toujours connecté");
    let unknown = ChannelId::new(999).unwrap();
    let nowhere = ClientMessage::MoveVoice {
        user_id: bob_id,
        channel_id: unknown,
    };
    assert_eq!(admin.request(nowhere).await, Err(ErrorCode::NotFound));
}

/// F108, F110 : couper un utilisateur inconnu donne `not_found` ; déplacer
/// quelqu'un vers le canal où il est déjà donne `invalid_state`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn impossible_moderation_targets_are_refused() {
    let (server, _admin_client, mut admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut bob = Member::connect(&server, "bob").await;
    bob.request(ClientMessage::JoinVoice {
        channel_id: lobby,
        self_voice: disvoice_protocol::SelfVoice::Open,
    })
    .await
    .unwrap();
    let same_channel = ClientMessage::MoveVoice {
        user_id: bob.user_id,
        channel_id: lobby,
    };
    assert_eq!(
        admin.request(same_channel).await,
        Err(ErrorCode::InvalidState)
    );
    let unknown = UserId::new(999).unwrap();
    assert_eq!(
        admin.request(mute(unknown, ServerMute::Muted)).await,
        Err(ErrorCode::NotFound)
    );
}

/// F108 : un admin peut couper un autre admin ; en vocal, celui-ci ne peut
/// plus se dire en train de parler.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_admin_can_mute_another_admin() {
    let (server, _admin_client, mut admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut bob = Member::connect(&server, "bob").await;
    let bob_id = bob.user_id;
    admin
        .connection
        .set_role(bob_id, Role::Admin)
        .await
        .unwrap();
    bob.request(ClientMessage::JoinVoice {
        channel_id: lobby,
        self_voice: disvoice_protocol::SelfVoice::Open,
    })
    .await
    .unwrap();
    admin
        .request(mute(bob_id, ServerMute::Muted))
        .await
        .unwrap();
    let changed = ServerMessage::ServerMuteChanged {
        user_id: bob_id,
        state: ServerMute::Muted,
    };
    bob.expect(|message| *message == changed).await;
    let speaking = ClientMessage::SetSpeaking {
        state: SpeakingState::Speaking,
    };
    assert_eq!(bob.request(speaking).await, Err(ErrorCode::InvalidState));
}

/// F108, F109 : un utilisateur connu hors ligne peut être coupé ; la
/// coupure est annoncée à tous, et il revient en vocal coupé, sans pouvoir
/// se dire en train de parler.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_offline_user_is_muted_and_comes_back_muted() {
    let (server, _admin_client, mut admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut watcher = Member::connect(&server, "temoin").await;
    let bob_client = Client::new();
    let bob = Member::connect_as(&server, bob_client.twin(), "bob").await;
    let bob_id = bob.user_id;

    bob.connection.close().await.unwrap();
    let gone = ServerMessage::UserDisconnected { user_id: bob_id };
    watcher.expect(|message| *message == gone).await;
    admin
        .request(mute(bob_id, ServerMute::Muted))
        .await
        .unwrap();
    let changed = ServerMessage::ServerMuteChanged {
        user_id: bob_id,
        state: ServerMute::Muted,
    };
    watcher.expect(|message| *message == changed).await;

    let mut bob = Member::connect_as(&server, bob_client.twin(), "bob").await;
    bob.request(ClientMessage::JoinVoice {
        channel_id: lobby,
        self_voice: disvoice_protocol::SelfVoice::Open,
    })
    .await
    .unwrap();
    let joined = watcher
        .expect(|message| matches!(message, ServerMessage::VoiceJoined { user_id, .. } if *user_id == bob_id))
        .await;
    assert!(
        matches!(
            joined,
            ServerMessage::VoiceJoined {
                server_mute: ServerMute::Muted,
                ..
            }
        ),
        "{joined:?}"
    );
    let speaking = ClientMessage::SetSpeaking {
        state: SpeakingState::Speaking,
    };
    assert_eq!(bob.request(speaking).await, Err(ErrorCode::InvalidState));
}
