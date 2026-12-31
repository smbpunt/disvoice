//! Startup with a mirror file, against a real server: the four
//! cases (empty database or not, file absent, V1 or version 2) and the initial
//! password, read only on an empty database (F50, F52, F78).

mod common;
mod mirror_common;
mod support;

use common::Client;
use disvoice_client_core::ConnectError;
use disvoice_client_core::Role;
use disvoice_protocol::ErrorCode;
use disvoice_server::{DEFAULT_CONFIG, StartError};
use mirror_common::{Paths, channel_block, mirror_file, start_mirrored, try_start};

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("free port");
    listener.local_addr().expect("address").port()
}

/// Empty database, file absent: the default file is written, the database
/// created from it, and the identifiers written into the file.
#[tokio::test]
async fn empty_base_without_file_writes_the_default_file() {
    let paths = Paths::new();
    // The default file listens on ports 7443 and 7444: if they are
    // taken on this machine, only the startup fails, after the write.
    match try_start(&paths, None).await {
        Ok(server) => server.shutdown().await,
        Err(StartError::Io(error)) if error.kind() == std::io::ErrorKind::AddrInUse => {}
        Err(error) => panic!("startup: {error}"),
    }
    let text = paths.read();
    assert!(text.starts_with(&DEFAULT_CONFIG[..200]), "{text}");
    assert!(text.contains("id = 4"), "identifiers written:\n{text}");
}

/// Empty database, version 2 file: the database is created from the file, the
/// password comes from `DISVOICE_INITIAL_PASSWORD`; at restart, another
/// initial password is ignored.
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
    assert_eq!(chief.welcome().role(), Role::Admin);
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

/// Existing database, file absent: it is written from the database, fully
/// commented.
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
        "commented header:\n{text}"
    );
    server.shutdown().await;
}

/// Existing database, V1 file: set aside as `disvoice.toml.v1`, new mirror
/// written from the database, with the network and admins of the V1.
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
    assert_eq!(server.local_addr().port(), port, "V1 network kept");
    let aside = std::fs::read_to_string(paths.file.with_file_name("disvoice.toml.v1")).unwrap();
    assert_eq!(aside, legacy);
    let text = paths.read();
    assert!(text.contains("config_version = 2"), "{text}");
    assert!(
        text.contains("name = \"accueil\""),
        "the database is authoritative:\n{text}"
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
    assert_eq!(connection.welcome().role(), Role::Admin, "V1 admins kept");
    drop(connection);
    server.shutdown().await;
}

/// Empty database, V1 file: startup refused with a clear message, file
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

/// Existing database, invalid file: the server starts on the last
/// synchronized version, without touching the file.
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

/// `shutdown` returns once the database is closed, members still connected
/// or not: its folder can be copied at once, without the temporary files of
/// SQLite.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn shutdown_returns_once_the_database_is_closed() {
    let (paths, admin) = (Paths::new(), Client::new());
    paths.write(&mirror_file(&admin, ""));
    for round in 0..5 {
        let server = start_mirrored(&paths).await;
        let mut connected = Vec::new();
        for index in 0..4 {
            let client = Client::new();
            let nickname = format!("membre{round}{index}");
            let connection = client.connect(server.local_addr(), &nickname, None).await;
            connected.push((client, connection.unwrap()));
        }
        server.shutdown().await;
        let files = std::fs::read_dir(&paths.data).unwrap();
        let names: Vec<_> = files.map(|file| file.unwrap().file_name()).collect();
        let open = names.iter().any(|name| {
            let name = name.to_string_lossy();
            name.ends_with("-wal") || name.ends_with("-shm")
        });
        assert!(!open, "{names:?}");
    }
}
