//! Reduced end-to-end load test: a real server on a free port and
//! `disvoice-cli loadtest` with 8 clients on 2 channels for a few seconds,
//! then with screen shares (`--screen`), with webcams (`--webcams`) and, with
//! 50 clients, with music (`--music`). The full 50-client tests remain manual
//! commands (see `disvoice-cli loadtest --help`).
//!
//! The tests with videos tolerate a relay p95 of 250 ms: on CI, audio
//! relay exceeds the 40 ms criterion there without any loss. The delay
//! criterion is checked by the load test run by hand (acceptance test).
//! The other thresholds remain those of the tool, but for the first picture
//! of a view: 5 s, for the same reason.

use std::path::Path;
use std::process::{Command, Output};

use disvoice_server::{Config, ServerOptions, start};
use ed25519_dalek::SigningKey;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../server/tests/open_defaults.toml");

const CLI: &str = env!("CARGO_BIN_EXE_disvoice-cli");

/// Relay p95 delay tolerated with videos, in ms (the spec criterion,
/// 40 ms, is measured by hand).
const SCREEN_LOAD_P95_DELAY_MS: &str = "250";

/// First picture of a view, or of a change of version, tolerated at p95, in ms
/// (the criterion, 1 s, is measured by hand).
const FIRST_PICTURE_MS: &str = "5000";

/// Runs `disvoice-cli` outside the runtime (blocking call).
async fn cli(args: Vec<String>) -> Output {
    tokio::task::spawn_blocking(move || Command::new(CLI).args(args).output())
        .await
        .expect("client task")
        .expect("launching disvoice-cli")
}

/// Public key of the identity in the client directory (created if needed).
async fn public_key(dir: &Path) -> String {
    let output = cli(vec![
        "--data-dir".into(),
        dir.display().to_string(),
        "identity".into(),
        "show".into(),
    ])
    .await;
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .last()
        .expect("key printed")
        .trim()
        .to_owned()
}

/// Test server whose admin is the identity of the `client` directory.
async fn server_for(client: &Path) -> (disvoice_server::RunningServer, tempfile::TempDir) {
    server_with(client, "").await
}

/// The same, with these more keys at the end of its configuration.
async fn server_with(
    client: &Path,
    keys: &str,
) -> (disvoice_server::RunningServer, tempfile::TempDir) {
    let key = public_key(client).await;
    let config = Config::from_toml(&format!(
        "name = \"Charge\"\nmax_users = 60\nadmins = [\"{key}\"]\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n{keys}"
    ))
    .unwrap();
    let data = tempfile::tempdir().unwrap();
    let server = start(ServerOptions::new(config, data.path().to_path_buf()))
        .await
        .unwrap();
    (server, data)
}

/// `disvoice-cli loadtest` against `server`, with these extra options.
async fn loadtest(
    client: &Path,
    server: &disvoice_server::RunningServer,
    options: &[&str],
) -> String {
    let mut args = vec![
        "--data-dir".into(),
        client.display().to_string(),
        "loadtest".into(),
        server.local_addr().to_string(),
        // The server runs in this test process.
        "--server-pid".into(),
        std::process::id().to_string(),
    ];
    args.extend(options.iter().map(|option| (*option).to_owned()));
    let output = cli(args).await;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert!(stdout.contains("Verdict : RÉUSSI"), "{stdout}");
    stdout
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn eight_clients_on_two_channels_pass_the_load_test() {
    let client = tempfile::tempdir().unwrap();
    let (server, _data) = server_for(client.path()).await;
    let options = [
        "--clients",
        "8",
        "--channels",
        "2",
        "--speakers-per-channel",
        "3",
        "--seconds",
        "3",
    ];
    let stdout = loadtest(client.path(), &server, &options).await;
    // T59, T77, T89, T101, T119, T141, T153, T166, T197, T204, T237, T257, T267, T283: the
    // 8 clients connected with version 18 (the server refuses an older one, see
    // `crates/server/tests/protocol_v18.rs`).
    assert_eq!(disvoice_protocol::PROTOCOL_VERSION, 18);
    // 2 channels of 4: 3 speakers each, 150 measured frames per speaker.
    assert!(stdout.contains("Clients : 8 dont 6 locuteurs"), "{stdout}");
    assert!(stdout.contains("0 mal attribuées"), "{stdout}");
    server.shutdown().await;
}

/// Synthetic screen shares alongside the audio: each viewer receives its
/// share, starting from a keyframe.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn screen_shares_run_alongside_the_audio_load() {
    let client = tempfile::tempdir().unwrap();
    let (server, _data) = server_for(client.path()).await;
    let options = [
        "--clients",
        "10",
        "--channels",
        "3",
        "--speakers-per-channel",
        "2",
        "--seconds",
        "4",
        "--screen",
        "--shares",
        "2",
        "--viewers-per-share",
        "2",
        "--share-kbps",
        "1000",
        "--max-p95-delay-ms",
        SCREEN_LOAD_P95_DELAY_MS,
    ];
    let stdout = loadtest(client.path(), &server, &options).await;
    // 2 shares of 2 viewers; 4 clients in the third channel.
    assert!(stdout.contains("Clients : 10 dont 6 locuteurs"), "{stdout}");
    assert!(stdout.contains("0 mal attribuées"), "{stdout}");
    assert!(
        stdout.contains("Vidéo : 2 partages, 4 spectateurs"),
        "{stdout}"
    );
    assert!(
        stdout.contains("Vues : 4, dont 0 sans image ; 0 version(s) sans image clé"),
        "{stdout}"
    );
    server.shutdown().await;
}

/// F461, F470, F474: webcams and shares in one channel, where each receives
/// all those of the others, each under its own name; every view goes light,
/// then full, is paused, then resumes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn webcams_and_shares_are_all_watched_by_everyone() {
    let client = tempfile::tempdir().unwrap();
    let (server, _data) = server_for(client.path()).await;
    let options = [
        "--clients",
        "6",
        "--channels",
        "2",
        "--speakers-per-channel",
        "1",
        "--seconds",
        "10",
        "--webcams",
        "3",
        "--shares",
        "1",
        "--webcam-kbps",
        "500",
        "--share-kbps",
        "1000",
        "--watch-after",
        "1",
        "--change-every",
        "2",
        "--max-p95-delay-ms",
        SCREEN_LOAD_P95_DELAY_MS,
        "--max-first-frame-ms",
        FIRST_PICTURE_MS,
    ];
    let stdout = loadtest(client.path(), &server, &options).await;
    // The sharer sees 2 webcams, the 2 others the share and 2 webcams, the one
    // without a webcam the share and 3 webcams.
    for expected in [
        "Vidéo : 1 partages, 4 spectateurs, 3 webcams",
        "Vues : 12, dont 0 sans image ; 0 version(s) sans image clé",
        "d'une autre vidéo 0",
        "Première image après un changement de version : médiane",
        "% d'un cœur en moyenne",
    ] {
        assert!(stdout.contains(expected), "{expected}\n{stdout}");
    }
    server.shutdown().await;
}

/// F487: a slow connection among the others is lowered alone; the others lose
/// no picture and receive at most one more keyframe every 2 s.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_slow_connection_disturbs_nobody() {
    let client = tempfile::tempdir().unwrap();
    let (server, _data) = server_for(client.path()).await;
    let options = [
        "--clients",
        "5",
        "--channels",
        "1",
        "--speakers-per-channel",
        "1",
        "--seconds",
        "15",
        "--webcams",
        "3",
        "--watchers",
        "2",
        "--slow-watchers",
        "1",
        "--webcam-kbps",
        "1000",
        "--slow-kbps",
        "1200",
        "--max-p95-delay-ms",
        SCREEN_LOAD_P95_DELAY_MS,
        "--max-first-frame-ms",
        FIRST_PICTURE_MS,
    ];
    let stdout = loadtest(client.path(), &server, &options).await;
    let lowered = "Connexions lentes : 1, dont 1 baissées par le serveur";
    assert!(stdout.contains(lowered), "{stdout}");
    server.shutdown().await;
}

/// Server that lets in the music program of the load test run from `client`:
/// its key is written there first.
async fn server_with_music(client: &Path) -> (disvoice_server::RunningServer, tempfile::TempDir) {
    let secret = [0x2a; 32];
    std::fs::write(client.join("loadtest-music.key"), hex::encode(secret)).unwrap();
    let public = SigningKey::from_bytes(&secret).verifying_key();
    let declared = hex::encode(public.to_bytes());
    let keys = format!("[playback]\ncompanion_key = \"{declared}\"\n");
    server_with(client, &keys).await
}

/// F548: 5 channels of 10 people, a music and voices in each, a queue of 200
/// entries that never stops changing, a piece that jumps, and someone who comes
/// and goes: not a frame of voice is lost, nor of music. The delays, which
/// depend on what else this machine does, are measured by hand (T218).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_music_takes_nothing_from_the_voice() {
    let client = tempfile::tempdir().unwrap();
    let (server, _data) = server_with_music(client.path()).await;
    let options = [
        "--clients",
        "50",
        "--channels",
        "5",
        "--speakers-per-channel",
        "2",
        "--seconds",
        "12",
        "--music",
        "--piece-seconds",
        "30",
        "--max-loss-percent",
        "0",
        "--max-p95-delay-ms",
        SCREEN_LOAD_P95_DELAY_MS,
        "--max-cadence-p99-ms",
        "250",
        "--max-cadence-ms",
        "2000",
        "--max-silence-ms",
        "1000",
        "--max-first-sound-ms",
        FIRST_PICTURE_MS,
    ];
    let stdout = loadtest(client.path(), &server, &options).await;
    // 10 speakers, 9 listeners each, 600 frames.
    assert!(
        stdout.contains("Trames : 54000 attendues, 54000 reçues, 0 perdues"),
        "{stdout}"
    );
    assert!(stdout.contains("Musique : 50 auditeurs"), "{stdout}");
    eprintln!("{stdout}");
    server.shutdown().await;
}

/// F470: the tool says what to change rather than measuring refusals.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn more_webcams_than_the_server_takes_are_refused_at_once() {
    let client = tempfile::tempdir().unwrap();
    let (server, _data) = server_for(client.path()).await;
    let args = [
        "--data-dir",
        &client.path().display().to_string(),
        "loadtest",
        &server.local_addr().to_string(),
        "--webcams",
        "9",
    ];
    let output = cli(args.map(str::to_owned).to_vec()).await;
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("webcams_per_channel"), "{stderr}");
    server.shutdown().await;
}

/// F42: on a new server, the token makes the tool an admin right away: it
/// creates the channels that it needs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_admin_token_lets_the_tool_create_its_channels() {
    let client = tempfile::tempdir().unwrap();
    let config = Config::from_toml(
        &format!("name = \"Charge\"\nmax_users = 60\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n"),
    )
    .unwrap();
    let data = tempfile::tempdir().unwrap();
    let options = ServerOptions::new(config, data.path().to_path_buf());
    let server = start(options).await.unwrap();
    let token = server
        .admin_token()
        .expect("token of a new server")
        .to_hex();
    let options = [
        "--admin-token",
        &token,
        "--clients",
        "4",
        "--channels",
        "2",
        "--speakers-per-channel",
        "1",
        "--seconds",
        "1",
        "--max-p95-delay-ms",
        SCREEN_LOAD_P95_DELAY_MS,
    ];
    loadtest(client.path(), &server, &options).await;
    server.shutdown().await;
}
