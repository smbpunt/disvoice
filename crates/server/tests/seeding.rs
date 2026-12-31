//! F52: an empty database is created from the configuration, by the same
//! engine as an applied configuration (channels, categories, channel
//! settings, admins, bans, limits). An existing database is not
//! recreated.

mod common;

use common::{Client, config, start_server};
use disvoice_client_core::ConnectError;
use disvoice_client_core::Role;
use disvoice_protocol::{Bitrate, ChannelAudience, ChannelKind, ErrorCode, HistoryMode};
use disvoice_server::{Config, DEFAULT_CONFIG};

/// The default file, on loopback and free ports.
fn default_config_on_free_port() -> Config {
    let text = DEFAULT_CONFIG
        .replace("bind_address = \"0.0.0.0\"", "bind_address = \"127.0.0.1\"")
        .replace("websocket_port = 7443", "websocket_port = 0")
        .replace("audio_port = 7444", "audio_port = 0");
    Config::from_toml(&text).unwrap()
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
            playback: disvoice_protocol::PlaybackPolicy::default(),
            share: disvoice_protocol::SharePolicy::Everyone,
            bitrate: Bitrate::DEFAULT,
            webcam: disvoice_protocol::SharePolicy::Everyone,
        }
    );
    assert_eq!(
        snapshot.channels[3].kind,
        ChannelKind::Voice {
            playback: disvoice_protocol::PlaybackPolicy::default(),
            share: disvoice_protocol::SharePolicy::Everyone,
            bitrate: Bitrate::from_kbps(96).unwrap(),
            webcam: disvoice_protocol::SharePolicy::Everyone,
        }
    );
    connection.close().await.unwrap();
    let token = server.admin_token();
    server.shutdown().await;

    // Restart with another configuration: the database does not change.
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
    // The unused admin token stays the same.
    assert_eq!(restarted.admin_token(), token);
    restarted.shutdown().await;
}

/// Everything described by the version 2 format goes into the new database:
/// admins, bans, history and access of the channels.
#[tokio::test]
async fn admins_bans_and_channel_settings_are_seeded() {
    let (admin, banned, member) = (Client::new(), Client::new(), Client::new());
    let text = format!(
        "config_version = 2\nname = \"Neuf\"\nmax_users = 5\ndefault_bitrate_kbps = 48\n\
         admins = [\"{}\"]\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[bans]]\npublic_key = \"{}\"\n\
         [[channels]]\nname = \"admins\"\ntype = \"text\"\naudience = \"admins\"\n\
         [[channels]]\nname = \"annonces\"\ntype = \"text\"\nhistory = \"full\"\n",
        admin.identity.public_key().to_hex(),
        banned.identity.public_key().to_hex()
    );
    let data = tempfile::tempdir().unwrap();
    let server = start_server(Config::from_toml(&text).unwrap(), data.path()).await;
    let chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    assert_eq!(chief.welcome().role(), Role::Admin);
    let seen = &chief.welcome().server.channels;
    assert_eq!(seen[0].audience, ChannelAudience::Admins);
    assert_eq!(seen[1].history, HistoryMode::Full);
    let error = banned
        .connect(server.local_addr(), "banni", None)
        .await
        .err()
        .unwrap();
    assert!(
        matches!(error, ConnectError::Rejected(ErrorCode::Banned { .. })),
        "{error:?}"
    );
    let plain = member
        .connect(server.local_addr(), "membre", None)
        .await
        .unwrap();
    assert_eq!(plain.welcome().role(), Role::Member);
    let visible: Vec<&str> = plain
        .welcome()
        .server
        .channels
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(visible, ["annonces"]);
    server.shutdown().await;
}
