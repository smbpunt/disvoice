//! Partages d'écran annoncés sur un vrai serveur, sans média (F118 à F120,
//! F124) : 4ᵉ partage refusé, droit du canal, arrêt par un admin, arrêt au
//! départ du vocal et au changement de droit, spectateurs, session
//! « écran » refusée à qui ne partage ni ne regarde. Le média de la
//! session « écran » : `screen_relay.rs`.

mod common;
mod voice_common;

use common::Client;
use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, IceCandidateLine, MediaSession, Role, ServerMessage,
    SessionDescription, ShareAudio, SharePolicy, ShareSource, ShareStopReason, UserId,
};
use voice_common::{Member, VoiceServer, start_with_admin};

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

/// Membre connecté et assis dans `channel`, sans session WebRTC.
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

/// F118, F120 : 3 partages au plus par canal, un seul par utilisateur,
/// hors vocal refusé ; les partages en cours sont dans l'accueil, et
/// annoncés à ceux qui voient le canal.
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

/// F119 : droit du canal ; un changement à chaud arrête les partages qui
/// ne sont plus permis, après la nouvelle disposition.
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

/// F119 : le droit de partager ne se règle que sur un canal vocal qui
/// existe.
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
        "un canal texte ne partage pas"
    );
    assert_eq!(
        admin
            .request(share_right(ChannelId::new(999).unwrap()))
            .await,
        Err(ErrorCode::NotFound)
    );
}

/// F124 : arrêt par le partageur ou par un admin, jamais par un autre
/// membre ; arrêt au départ du vocal, au déplacement et à la déconnexion.
#[tokio::test]
async fn shares_stop_by_their_owner_an_admin_or_leaving_voice() {
    let (server, mut admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut alice = seated(&server, "alice", lobby).await;
    let mut bob = seated(&server, "bob", lobby).await;
    let (alice_id, bob_id) = (alice.user_id, bob.user_id);

    alice.request(start_share()).await.unwrap();
    let stop_alice = ClientMessage::StopShare { user_id: alice_id };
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

/// F120 : on regarde un partage de son canal, pas le sien. Qui ne regarde
/// plus rien (et ne partage pas) ne peut pas ouvrir de session « écran » ;
/// le serveur n'y fait jamais d'offre, une réponse y est donc hors d'état.
#[tokio::test]
async fn spectators_watch_shares_of_their_channel() {
    let (server, _admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut alice = seated(&server, "alice", lobby).await;
    let mut bob = seated(&server, "bob", lobby).await;
    let mut carol = seated(&server, "carol", server.other).await;
    alice.request(start_share()).await.unwrap();
    let watch = |user_id| ClientMessage::WatchShare { user_id };
    assert_eq!(bob.request(watch(alice.user_id)).await, Ok(()));
    assert_eq!(
        carol.request(watch(alice.user_id)).await,
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(
        alice.request(watch(alice.user_id)).await,
        Err(ErrorCode::NotFound)
    );
    assert_eq!(
        bob.request(watch(carol.user_id)).await,
        Err(ErrorCode::NotFound)
    );
    assert_eq!(bob.request(ClientMessage::UnwatchShare).await, Ok(()));
    let offer = ClientMessage::SdpOffer {
        session: MediaSession::Screen,
        sdp: SessionDescription::new("v=0\r\n").unwrap(),
    };
    assert_eq!(bob.request(offer).await, Err(ErrorCode::InvalidState));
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

/// F119 : rétrogradé, un admin qui partage dans un canal « admins » voit
/// son partage arrêté (`not_allowed`).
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
