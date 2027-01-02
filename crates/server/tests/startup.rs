//! Startup with a mirror file, against a real server: the four
//! cases (empty database or not, file absent, V1, version 2 or 3) and the initial
//! password, read only on an empty database (F50, F52, F78).

mod common;
mod mirror_common;
mod support;

use common::Client;
use disvoice_client_core::ConnectError;
use disvoice_client_core::Role;
use disvoice_protocol::{ErrorCode, MessageBody};
use disvoice_server::{DEFAULT_CONFIG, StartError};
use mirror_common::{Paths, channel_block, has_channel, mirror_file, start_mirrored, try_start};

/// The file provided with the `0.15`, which is still that of the `0.14`.
const FILE_OF_0_15: &str = include_str!("frozen/betas/0.14.0-beta.1.toml");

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
    assert!(has_channel(&text, 4), "identifiers written:\n{text}");
}

/// Empty database, version 3 file: the database is created from the file, the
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
    assert!(has_channel(&text, 1) && has_channel(&text, 2), "{text}");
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
    assert!(text.contains("config_version = 3"), "{text}");
    assert!(text.contains("name = \"accueil\""), "{text}");
    assert!(text.contains(&admin.identity.public_key().to_hex()));
    assert!(
        text.contains("format version 3"),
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
    assert!(text.contains("config_version = 3"), "{text}");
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

/// Existing database, file of the `0.15` (version 2): set aside as
/// `disvoice.toml.v2`, new file written from the database, which keeps its
/// channels, its messages, its settings and its admins; only the network of
/// the old file goes on.
#[tokio::test]
async fn the_file_of_the_previous_version_is_replaced() {
    let (paths, admin) = (Paths::new(), Client::new());
    let closed = channel_block(None, "fermé", "text") + "view = []\n";
    paths.write(&mirror_file(&admin, &closed));
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let channel = chief.welcome().server.channels[0].id;
    let body = MessageBody::new("gardé").unwrap();
    chief.send_message(channel, body).await.unwrap();
    drop(chief);
    server.shutdown().await;

    let port = free_port();
    let old = FILE_OF_0_15
        .replace("websocket_port = 7443", &format!("websocket_port = {port}"))
        .replace("audio_port = 7444", "audio_port = 0")
        .replace("bind_address = \"0.0.0.0\"", "bind_address = \"127.0.0.1\"");
    paths.write(&old);
    let server = start_mirrored(&paths).await;
    assert_eq!(server.local_addr().port(), port, "network kept");
    let aside = std::fs::read_to_string(paths.file.with_file_name("disvoice.toml.v2")).unwrap();
    assert_eq!(aside, old);
    let text = paths.read();
    for line in ["config_version = 3", "name = \"fermé\"", "view = []"] {
        assert!(text.lines().any(|found| found == line), "{line}:\n{text}");
    }
    assert!(!text.contains("Partie en cours"), "{text}");
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    assert_eq!(chief.welcome().role(), Role::Admin);
    let kept = chief.fetch_history(channel, None).await;
    assert_eq!(kept.unwrap().messages.len(), 1);
    drop(chief);
    server.shutdown().await;
    // Nothing more to set aside the next time.
    start_mirrored(&paths).await.shutdown().await;
    assert_eq!(paths.read(), text);
}

/// The data folder of the `0.15` holds a synchronized version in version 2:
/// its network stays when the file is missing, an invalid file does not stop
/// the server, and a file already converted by hand is applied, not lost.
#[tokio::test]
async fn the_synchronized_version_of_the_previous_version_still_serves() {
    let (paths, admin) = (Paths::new(), Client::new());
    paths.write(&mirror_file(&admin, &channel_block(None, "un", "text")));
    start_mirrored(&paths).await.shutdown().await;
    let current = paths.read();
    let port = free_port();
    let old = FILE_OF_0_15
        .replace("websocket_port = 7443", &format!("websocket_port = {port}"))
        .replace("audio_port = 7444", "audio_port = 0")
        .replace("bind_address = \"0.0.0.0\"", "bind_address = \"127.0.0.1\"");
    let synced = paths.data.join("disvoice.synced.toml");
    assert!(synced.exists());

    std::fs::write(&synced, &old).unwrap();
    std::fs::remove_file(&paths.file).unwrap();
    let server = start_mirrored(&paths).await;
    assert_eq!(server.local_addr().port(), port, "network kept");
    server.shutdown().await;

    std::fs::write(&synced, &old).unwrap();
    paths.write("config_version = 2\nname = ");
    let server = start_mirrored(&paths).await;
    assert_eq!(server.local_addr().port(), port, "started all the same");
    server.shutdown().await;
    assert_eq!(paths.read(), "config_version = 2\nname = ");

    std::fs::write(&synced, &old).unwrap();
    paths.write(&current.replace("name = \"un\"", "name = \"deux\""));
    start_mirrored(&paths).await.shutdown().await;
    assert!(paths.read().contains("name = \"deux\""), "{}", paths.read());
}

/// Existing database, file edited while stopped with a role that does not
/// exist: like any invalid file, it is left as it is and the server starts.
#[tokio::test]
async fn a_list_with_an_unknown_role_does_not_stop_the_startup() {
    let (paths, admin) = (Paths::new(), Client::new());
    paths.write(&mirror_file(&admin, &channel_block(None, "un", "text")));
    start_mirrored(&paths).await.shutdown().await;
    let wrong = paths.read().replace("name = \"un\"", "name = \"deux\"") + "view = [\"Membr\"]\n";
    paths.write(&wrong);
    let server = start_mirrored(&paths).await;
    let chief = admin.connect(server.local_addr(), "chef", None).await;
    let chief = chief.unwrap();
    assert_eq!(chief.welcome().server.channels[0].name.as_str(), "un");
    drop(chief);
    server.shutdown().await;
    assert_eq!(paths.read(), wrong);
}

/// Empty database, file of the `0.15`: startup refused with a clear message,
/// file intact.
#[tokio::test]
async fn the_file_of_the_previous_version_creates_no_server() {
    let paths = Paths::new();
    paths.write(FILE_OF_0_15);
    let error = try_start(&paths, None).await.err().unwrap();
    assert!(error.to_string().contains("config_version = 3"), "{error}");
    assert_eq!(paths.read(), FILE_OF_0_15);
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
    assert!(error.to_string().contains("config_version = 3"), "{error}");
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
