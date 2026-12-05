//! Adresse audio publique donnée par un nom d'hôte, sur un vrai serveur :
//! le nom est résolu et l'audio passe par l'adresse obtenue.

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
    // `localhost` rend 127.0.0.1 (et souvent ::1) : le serveur écoute en
    // IPv4, c'est donc 127.0.0.1 qui est annoncée, au port du relais.
    let public = format!("localhost:{}", relay.address.port());
    let server = start_server(config_on(ports, Some(&public), ""), data.path()).await;
    let mut managed = Managed::new();
    let id = managed.add(server.local_addr(), "alice");
    managed
        .wait("connecté", |m| {
            m.manager.status(id) == Some(&ConnectionStatus::Connected)
        })
        .await;
    let lobby = channel_named(&managed, id, "salon");
    managed.manager.join_voice(id, lobby).unwrap();
    managed
        .wait("vocal établi par le nom résolu", |m| {
            m.saw(id, |e| {
                e.kind == ServerEventKind::Voice(VoiceStatus::Connected(lobby))
            })
        })
        .await;

    // Le relais coupé, l'audio tombe : il passait bien par lui.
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
