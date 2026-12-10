//! Automatic reconnection (F08) on real servers: the server
//! stops then restarts on the same ports and the same data, the client
//! comes back alone, finds its state and its voice channel, and audio flows again;
//! a WebRTC session lost while the WebSocket lives is reopened, and
//! reported unreachable after repeated failures; no reconnection after
//! a ban.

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

/// Number of times the voice session was established on `channel`.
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

/// Test server around a started server, for `Speaker`.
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
    managed.wait("connected", |m| connected(m, id)).await;
    let lobby = channel_named(&managed, id, "salon");
    managed.manager.join_voice(id, lobby).unwrap();
    managed
        .wait("voice established", |m| {
            voice_connections(m, id, lobby) == 1
        })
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

    // Same port, same data: the client comes back alone in its channel.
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

    // Audio flows again, in both directions.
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
    managed.wait("connected", |m| connected(m, id)).await;
    let lobby = channel_named(&managed, id, "salon");
    managed.manager.join_voice(id, lobby).unwrap();
    managed
        .wait("voice established through the public address", |m| {
            voice_connections(m, id, lobby) == 1
        })
        .await;

    // Audio path cut: ICE drops, the WebSocket stays open.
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
        "the WebSocket should not have dropped"
    );

    let server = voice_server(&managed, id, server, data);
    let mut bob = Speaker::join(&server, "bob", lobby).await;
    managed.converse(id, &mut bob).await;
    bob.session.close().await;
    managed.manager.shutdown().await;
    server.server.shutdown().await;
}

/// Audio address unreachable from the start (case of a container without
/// public address): after several failures, the client announces audio
/// unreachable, keeps trying and connects as soon as the path opens.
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
    managed.wait("connected", |m| connected(m, id)).await;
    let lobby = channel_named(&managed, id, "salon");
    managed.manager.join_voice(id, lobby).unwrap();
    // Each failure waits for ICE to give up: one wait per failure.
    let interrupted = |m: &Managed| {
        m.events
            .iter()
            .filter(|e| e.kind == ServerEventKind::Voice(VoiceStatus::Interrupted(lobby)))
            .count()
    };
    for failures in 1..=2 {
        managed
            .wait("voice failure", |m| interrupted(m) == failures)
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

    // Hang up then rejoin: new request, "Joining" again.
    managed.manager.leave_voice();
    managed
        .wait("voice left", |m| {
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
        .wait("voice established after the failures", |m| {
            voice_connections(m, id, lobby) == 1
        })
        .await;
    assert!(
        !managed.saw(id, |e| matches!(
            e.kind,
            ServerEventKind::Status(ConnectionStatus::Reconnecting { .. })
        )),
        "the WebSocket should not have dropped"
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
    managed.wait("connected", |m| connected(m, id)).await;
    let me = managed.me(id);

    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    chief.ban(me, BanDuration::Permanent).await.unwrap();
    let banned = ConnectionStatus::Stopped(StopReason::Banned(BanExpiry::Permanent));
    managed
        .wait("stopped after ban", |m| {
            m.manager.status(id) == Some(&banned)
        })
        .await;

    // Longer than the maximum wait: no new attempt.
    let quiet = tokio::time::timeout(Duration::from_secs(2), managed.manager.next_event()).await;
    assert!(quiet.is_err(), "unexpected event: {quiet:?}");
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
