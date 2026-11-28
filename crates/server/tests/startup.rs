//! Démarrage avec un fichier miroir, contre un vrai serveur : les quatre
//! cas (base vide ou non, fichier absent, V1 ou version 2) et le mot de
//! passe initial, lu seulement sur une base vide (F50, F52, F78).

mod common;
mod mirror_common;
mod support;

use common::Client;
use disvoice_client_core::ConnectError;
use disvoice_protocol::{ErrorCode, Role};
use disvoice_server::{DEFAULT_CONFIG, StartError};
use mirror_common::{Paths, channel_block, mirror_file, start_mirrored, try_start};

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("port libre");
    listener.local_addr().expect("adresse").port()
}

/// Base vide, fichier absent : le fichier par défaut est écrit, la base
/// créée d'après lui, et les identifiants écrits dans le fichier.
#[tokio::test]
async fn empty_base_without_file_writes_the_default_file() {
    let paths = Paths::new();
    // Le fichier par défaut écoute sur les ports 7443 et 7444 : s'ils sont
    // pris sur cette machine, seul le démarrage échoue, après l'écriture.
    match try_start(&paths, None).await {
        Ok(server) => server.shutdown().await,
        Err(StartError::Io(error)) if error.kind() == std::io::ErrorKind::AddrInUse => {}
        Err(error) => panic!("démarrage : {error}"),
    }
    let text = paths.read();
    assert!(text.starts_with(&DEFAULT_CONFIG[..200]), "{text}");
    assert!(text.contains("id = 4"), "identifiants écrits :\n{text}");
}

/// Base vide, fichier version 2 : la base est créée depuis le fichier, le
/// mot de passe vient de `DISVOICE_INITIAL_PASSWORD` ; au redémarrage, un
/// autre mot de passe initial est ignoré.
#[tokio::test]
async fn empty_base_is_created_from_the_file_with_the_initial_password() {
    let (paths, admin) = (Paths::new(), Client::new());
    let blocks = channel_block(None, "accueil", "text") + &channel_block(None, "salon", "voice");
    paths.write(&mirror_file(&admin, &blocks));
    let server = try_start(&paths, Some("premier")).await.unwrap();
    let error = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .err()
        .unwrap();
    assert!(matches!(
        error,
        ConnectError::Rejected(ErrorCode::PasswordRequired)
    ));
    let chief = admin
        .connect(server.local_addr(), "chef", Some("premier"))
        .await
        .unwrap();
    assert_eq!(chief.welcome().role, Role::Admin);
    let names: Vec<&str> = chief
        .welcome()
        .server
        .channels
        .iter()
        .map(|channel| channel.name.as_str())
        .collect();
    assert_eq!(names, ["accueil", "salon"]);
    let text = paths.read();
    assert!(text.contains("id = 1") && text.contains("id = 2"), "{text}");
    assert!(text.contains("# Notes de l'admin, à garder."));
    drop(chief);
    server.shutdown().await;

    let restarted = try_start(&paths, Some("second")).await.unwrap();
    let error = admin
        .connect(restarted.local_addr(), "chef", Some("second"))
        .await
        .err()
        .unwrap();
    assert!(matches!(
        error,
        ConnectError::Rejected(ErrorCode::WrongPassword)
    ));
    assert!(
        admin
            .connect(restarted.local_addr(), "chef", Some("premier"))
            .await
            .is_ok()
    );
    restarted.shutdown().await;
}

/// Base existante, fichier absent : il est écrit depuis la base, entièrement
/// commenté.
#[tokio::test]
async fn missing_file_is_written_from_the_base() {
    let (paths, admin) = (Paths::new(), Client::new());
    paths.write(&mirror_file(
        &admin,
        &channel_block(None, "accueil", "text"),
    ));
    start_mirrored(&paths).await.shutdown().await;
    std::fs::remove_file(&paths.file).unwrap();
    let server = start_mirrored(&paths).await;
    let text = paths.read();
    assert!(text.contains("config_version = 2"), "{text}");
    assert!(text.contains("name = \"accueil\""), "{text}");
    assert!(text.contains(&admin.identity.public_key().to_hex()));
    assert!(
        text.contains("format version 2"),
        "en-tête commenté :\n{text}"
    );
    server.shutdown().await;
}

/// Base existante, fichier V1 : mis de côté en `disvoice.toml.v1`, miroir
/// neuf écrit depuis la base, avec le réseau et les admins du V1.
#[tokio::test]
async fn legacy_file_on_an_existing_base_is_replaced() {
    let (paths, admin, newcomer) = (Paths::new(), Client::new(), Client::new());
    paths.write(&mirror_file(
        &admin,
        &channel_block(None, "accueil", "text"),
    ));
    start_mirrored(&paths).await.shutdown().await;
    let port = free_port();
    let legacy = format!(
        "name = \"Ancien\"\npassword = \"secret\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         admins = [\"{}\"]\n[network]\nbind_address = \"127.0.0.1\"\n\
         websocket_port = {port}\naudio_port = 0\n\
         [[channels]]\nname = \"autre\"\ntype = \"text\"\n",
        newcomer.identity.public_key().to_hex()
    );
    paths.write(&legacy);
    let server = start_mirrored(&paths).await;
    assert_eq!(server.local_addr().port(), port, "réseau du V1 gardé");
    let aside = std::fs::read_to_string(paths.file.with_file_name("disvoice.toml.v1")).unwrap();
    assert_eq!(aside, legacy);
    let text = paths.read();
    assert!(text.contains("config_version = 2"), "{text}");
    assert!(
        text.contains("name = \"accueil\""),
        "la base fait foi :\n{text}"
    );
    assert!(!text.contains("name = \"autre\""), "{text}");
    assert!(
        !text.lines().any(|line| line.starts_with("password")),
        "{text}"
    );
    let connection = newcomer
        .connect(server.local_addr(), "nouveau", None)
        .await
        .unwrap();
    assert_eq!(
        connection.welcome().role,
        Role::Admin,
        "admins du V1 gardés"
    );
    drop(connection);
    server.shutdown().await;
}

/// Base vide, fichier V1 : démarrage refusé avec un message clair, fichier
/// intact.
#[tokio::test]
async fn legacy_file_on_an_empty_base_is_refused() {
    let paths = Paths::new();
    let legacy = "name = \"Ancien\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n";
    paths.write(legacy);
    let error = try_start(&paths, None).await.err().unwrap();
    assert!(error.to_string().contains("config_version = 2"), "{error}");
    assert_eq!(paths.read(), legacy);
}

/// Base existante, fichier invalide : le serveur démarre sur la dernière
/// version synchronisée, sans toucher au fichier.
#[tokio::test]
async fn invalid_file_on_an_existing_base_is_kept() {
    let (paths, admin) = (Paths::new(), Client::new());
    paths.write(&mirror_file(
        &admin,
        &channel_block(None, "accueil", "text"),
    ));
    start_mirrored(&paths).await.shutdown().await;
    let invalid = paths
        .read()
        .replace("max_users = 20", "max_users = \"beaucoup\"");
    paths.write(&invalid);
    let server = start_mirrored(&paths).await;
    let connection = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    assert_eq!(connection.welcome().server.channels.len(), 1);
    drop(connection);
    server.shutdown().await;
    assert_eq!(paths.read(), invalid);
}
