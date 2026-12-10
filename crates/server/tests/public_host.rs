//! Public audio address given by a host name, on a real server:
//! the name is resolved and audio passes through the obtained address.

mod common;
mod manager_common;
mod voice_common;

use common::start_server;
use disvoice_client_core::{ConnectionStatus, ServerEventKind, VoiceStatus};
use manager_common::{Managed, UdpRelay, channel_named, config_on, free_ports};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn voice_goes_through_the_resolved_host_name() {
    let ports = free_ports();
    let upstream = format!("127.0.0.1:{}", ports.1).parse().unwrap();
    let relay = UdpRelay::start(upstream).await;
    let data = tempfile::tempdir().unwrap();
    // `localhost` returns 127.0.0.1 (and often ::1): the server listens on
    // IPv4, so 127.0.0.1 is the one announced, at the relay port.
    let public = format!("localhost:{}", relay.address.port());
    let server = start_server(config_on(ports, Some(&public), ""), data.path()).await;
    let mut managed = Managed::new();
    let id = managed.add(server.local_addr(), "alice");
    managed
        .wait("connected", |m| {
            m.manager.status(id) == Some(&ConnectionStatus::Connected)
        })
        .await;
    let lobby = channel_named(&managed, id, "salon");
    managed.manager.join_voice(id, lobby).unwrap();
    managed
        .wait("voice established through the resolved name", |m| {
            m.saw(id, |e| {
                e.kind == ServerEventKind::Voice(VoiceStatus::Connected(lobby))
            })
        })
        .await;

    // The relay cut, audio drops: it did go through it.
    relay.cut(true);
    managed
        .wait("session vocale perdue avec le relais", |m| {
            m.saw(id, |e| {
                e.kind == ServerEventKind::Voice(VoiceStatus::Interrupted(lobby))
            })
        })
        .await;
    managed.manager.shutdown().await;
    server.shutdown().await;
}
