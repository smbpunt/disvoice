//! F52 : les canaux (et le nom) du fichier ne sont recopiés que dans une base
//! vide ; ensuite la base fait foi, même si le fichier change.

mod common;

use common::{Client, config, start_server};
use disvoice_protocol::{Bitrate, ChannelKind};
use disvoice_server::{Config, DEFAULT_CONFIG};

fn default_config_on_free_port() -> Config {
    let mut config = Config::from_toml(DEFAULT_CONFIG).unwrap();
    config.network.bind_address = "127.0.0.1".parse().unwrap();
    config.network.websocket_port = 0;
    config.network.audio_port = 0;
    config
}

#[tokio::test]
async fn configured_channels_are_created_only_in_an_empty_database() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(default_config_on_free_port(), data.path()).await;
    let client = Client::new();
    let connection = client
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let snapshot = connection.welcome().server.clone();
    assert_eq!(snapshot.name.as_str(), "Mon serveur Disvoice");
    let categories: Vec<&str> = snapshot
        .categories
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(categories, ["Général", "Jeux"]);
    let channels: Vec<&str> = snapshot.channels.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        channels,
        ["accueil", "discussion", "Salon vocal", "Partie en cours"]
    );
    assert_eq!(snapshot.channels[0].category_id, None);
    assert_eq!(
        snapshot.channels[2].kind,
        ChannelKind::Voice {
            bitrate: Bitrate::DEFAULT
        }
    );
    assert_eq!(
        snapshot.channels[3].kind,
        ChannelKind::Voice {
            bitrate: Bitrate::from_kbps(96).unwrap()
        }
    );
    connection.close().await.unwrap();
    let token = server.admin_token();
    server.shutdown().await;

    // Redémarrage avec un autre fichier : la base ne change pas.
    let other = config("[[channels]]\nname = \"autre\"\ntype = \"text\"");
    let restarted = start_server(other, data.path()).await;
    let again = client
        .connect(restarted.local_addr(), "alice", None)
        .await
        .unwrap();
    let after = &again.welcome().server;
    assert_eq!(after.name, snapshot.name);
    assert_eq!(after.categories, snapshot.categories);
    assert_eq!(after.channels, snapshot.channels);
    // Le jeton admin non utilisé reste le même.
    assert_eq!(restarted.admin_token(), token);
    restarted.shutdown().await;
}
