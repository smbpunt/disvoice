//! Reconnexion automatique (F08) sur de vrais serveurs : le serveur
//! s'arrête puis repart sur les mêmes ports et les mêmes données, le client
//! revient seul, retrouve son état et son canal vocal, et l'audio repasse ;
//! une session WebRTC perdue alors que le WebSocket vit est rouverte, et
//! signalée injoignable après des échecs répétés ; pas de reconnexion après
//! un bannissement.

mod common;
mod manager_common;
mod voice_common;

use std::time::Duration;

use common::{Client, start_server};
use disvoice_client_core::{ConnectionStatus, ServerEventKind, ServerId, StopReason, VoiceStatus};
use disvoice_protocol::{BanDuration, BanExpiry, ChannelId};
use manager_common::{Managed, UdpRelay, channel_named, config_on, free_ports};
use voice_common::{Speaker, VoiceServer};

fn connected(managed: &Managed, server: ServerId) -> bool {
    managed.manager.status(server) == Some(&ConnectionStatus::Connected)
}

/// Nombre de fois où la session vocale s'est établie sur `channel`.
fn voice_connections(managed: &Managed, server: ServerId, channel: ChannelId) -> usize {
    managed
        .events
        .iter()
        .filter(|event| {
            event.server == server
                && event.kind == ServerEventKind::Voice(VoiceStatus::Connected(channel))
        })
        .count()
}

/// Serveur de test autour d'un serveur démarré, pour `Speaker`.
fn voice_server(
    managed: &Managed,
    id: ServerId,
    server: disvoice_server::RunningServer,
    data: tempfile::TempDir,
) -> VoiceServer {
    VoiceServer {
        server,
        data,
        lobby: channel_named(managed, id, "salon"),
        other: channel_named(managed, id, "autre"),
        text: channel_named(managed, id, "texte"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn returns_to_its_voice_channel_after_a_server_restart() {
    let ports = free_ports();
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config_on(ports, None, ""), data.path()).await;
    let mut managed = Managed::new();
    let id = managed.add(server.local_addr(), "alice");
    managed.wait("connecté", |m| connected(m, id)).await;
    let lobby = channel_named(&managed, id, "salon");
    managed.manager.join_voice(id, lobby).unwrap();
    managed
        .wait("vocal établi", |m| voice_connections(m, id, lobby) == 1)
        .await;

    server.shutdown().await;
    managed
        .wait("reconnexion en cours", |m| {
            matches!(
                m.manager.status(id),
                Some(ConnectionStatus::Reconnecting { .. })
            )
        })
        .await;
    assert!(managed.saw(id, |e| e.kind
        == ServerEventKind::Voice(VoiceStatus::Interrupted(lobby))));

    // Même port, mêmes données : le client revient seul dans son canal.
    let server = start_server(config_on(ports, None, ""), data.path()).await;
    let synchronized_before = synchronizations(&managed, id);
    managed
        .wait("retour dans le canal vocal", |m| {
            connected(m, id)
                && synchronizations(m, id) > synchronized_before
                && voice_connections(m, id, lobby) == 2
        })
        .await;
    let me = managed.me(id);
    let state = managed.manager.state(id).unwrap();
    assert_eq!(state.voice_channel_of(me), Some(lobby));
    assert_eq!(managed.manager.active_voice(), Some((id, lobby)));

    // L'audio repasse, dans les deux sens.
    let server = voice_server(&managed, id, server, data);
    let mut bob = Speaker::join(&server, "bob", lobby).await;
    managed.converse(id, &mut bob).await;
    bob.session.close().await;
    managed.manager.shutdown().await;
    server.server.shutdown().await;
}

fn synchronizations(managed: &Managed, server: ServerId) -> usize {
    managed
        .events
        .iter()
        .filter(|event| event.server == server && event.kind == ServerEventKind::Synchronized)
        .count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn reopens_a_lost_voice_session_while_the_websocket_lives() {
    let ports = free_ports();
    let upstream = format!("127.0.0.1:{}", ports.1).parse().unwrap();
    let relay = UdpRelay::start(upstream).await;
    let data = tempfile::tempdir().unwrap();
    let config = config_on(ports, Some(&relay.address.to_string()), "");
    let server = start_server(config, data.path()).await;
    let mut managed = Managed::new();
    let id = managed.add(server.local_addr(), "alice");
    managed.wait("connecté", |m| connected(m, id)).await;
    let lobby = channel_named(&managed, id, "salon");
    managed.manager.join_voice(id, lobby).unwrap();
    managed
        .wait("vocal établi par l'adresse publique", |m| {
            voice_connections(m, id, lobby) == 1
        })
        .await;

    // Chemin audio coupé : ICE tombe, le WebSocket reste ouvert.
    relay.cut(true);
    managed
        .wait("session vocale perdue", |m| {
            m.saw(id, |e| {
                e.kind == ServerEventKind::Voice(VoiceStatus::Interrupted(lobby))
            })
        })
        .await;
    relay.cut(false);
    managed
        .wait("session vocale rouverte", |m| {
            voice_connections(m, id, lobby) == 2
        })
        .await;
    assert!(
        !managed.saw(id, |e| matches!(
            e.kind,
            ServerEventKind::Status(ConnectionStatus::Reconnecting { .. })
        )),
        "le WebSocket n'aurait pas dû tomber"
    );

    let server = voice_server(&managed, id, server, data);
    let mut bob = Speaker::join(&server, "bob", lobby).await;
    managed.converse(id, &mut bob).await;
    bob.session.close().await;
    managed.manager.shutdown().await;
    server.server.shutdown().await;
}

/// Adresse audio injoignable dès le départ (cas d'un conteneur sans
/// adresse publique) : après plusieurs échecs, le client annonce l'audio
/// injoignable, continue d'essayer et se connecte dès que le chemin s'ouvre.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn repeated_voice_failures_are_reported_as_unreachable() {
    let ports = free_ports();
    let upstream = format!("127.0.0.1:{}", ports.1).parse().unwrap();
    let relay = UdpRelay::start(upstream).await;
    relay.cut(true);
    let data = tempfile::tempdir().unwrap();
    let server = start_server(
        config_on(ports, Some(&relay.address.to_string()), ""),
        data.path(),
    )
    .await;
    let mut managed = Managed::new();
    let id = managed.add(server.local_addr(), "alice");
    managed.wait("connecté", |m| connected(m, id)).await;
    let lobby = channel_named(&managed, id, "salon");
    managed.manager.join_voice(id, lobby).unwrap();
    // Chaque échec attend l'abandon d'ICE : une attente par échec.
    let interrupted = |m: &Managed| {
        m.events
            .iter()
            .filter(|e| e.kind == ServerEventKind::Voice(VoiceStatus::Interrupted(lobby)))
            .count()
    };
    for failures in 1..=2 {
        managed
            .wait("échec vocal", |m| interrupted(m) == failures)
            .await;
    }
    managed
        .wait("audio injoignable", |m| {
            m.saw(id, |e| {
                e.kind == ServerEventKind::Voice(VoiceStatus::Unreachable(lobby))
            })
        })
        .await;
    assert_eq!(voice_connections(&managed, id, lobby), 0);

    // Raccrocher puis rejoindre : nouvelle demande, de nouveau « Joining ».
    managed.manager.leave_voice();
    managed
        .wait("vocal quitté", |m| {
            m.saw(id, |e| e.kind == ServerEventKind::Voice(VoiceStatus::Left))
        })
        .await;
    let before = managed.events.len();
    managed.manager.join_voice(id, lobby).unwrap();
    managed
        .wait("nouvelle connexion au vocal", |m| {
            m.events[before..].iter().any(|e| {
                e.server == id && e.kind == ServerEventKind::Voice(VoiceStatus::Joining(lobby))
            })
        })
        .await;

    relay.cut(false);
    managed
        .wait("vocal établi après les échecs", |m| {
            voice_connections(m, id, lobby) == 1
        })
        .await;
    assert!(
        !managed.saw(id, |e| matches!(
            e.kind,
            ServerEventKind::Status(ConnectionStatus::Reconnecting { .. })
        )),
        "le WebSocket n'aurait pas dû tomber"
    );
    managed.manager.shutdown().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_banned_client_does_not_reconnect() {
    let ports = free_ports();
    let admin = Client::new();
    let admins = format!("admins = [\"{}\"]", admin.identity.public_key().to_hex());
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config_on(ports, None, &admins), data.path()).await;
    let mut managed = Managed::new();
    let id = managed.add(server.local_addr(), "alice");
    managed.wait("connecté", |m| connected(m, id)).await;
    let me = managed.me(id);

    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    chief.ban(me, BanDuration::Permanent).await.unwrap();
    let banned = ConnectionStatus::Stopped(StopReason::Banned(BanExpiry::Permanent));
    managed
        .wait("arrêt après bannissement", |m| {
            m.manager.status(id) == Some(&banned)
        })
        .await;

    // Plus longtemps que l'attente maximale : aucune nouvelle tentative.
    let quiet = tokio::time::timeout(Duration::from_secs(2), managed.manager.next_event()).await;
    assert!(quiet.is_err(), "événement inattendu : {quiet:?}");
    assert!(!managed.saw(id, |e| matches!(
        e.kind,
        ServerEventKind::Status(ConnectionStatus::Reconnecting { .. })
    )));
    assert!(
        managed
            .manager
            .join_voice(id, channel_named(&managed, id, "salon"))
            .is_err()
    );
    managed.manager.shutdown().await;
    server.shutdown().await;
}
