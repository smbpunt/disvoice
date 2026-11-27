//! Test de charge réduit, de bout en bout : un vrai serveur sur un port
//! libre et `disvoice-cli loadtest` avec 8 clients sur 2 canaux pendant
//! quelques secondes. Le test à 50 clients reste une commande manuelle
//! (voir `disvoice-cli loadtest --help`).

use std::path::Path;
use std::process::{Command, Output};

use disvoice_server::{Config, ServerOptions, start};

const CLI: &str = env!("CARGO_BIN_EXE_disvoice-cli");

/// Lance `disvoice-cli` hors du runtime (appel bloquant).
async fn cli(args: Vec<String>) -> Output {
    tokio::task::spawn_blocking(move || Command::new(CLI).args(args).output())
        .await
        .expect("tâche du client")
        .expect("lancement de disvoice-cli")
}

/// Clé publique de l'identité du dossier client (créée au besoin).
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
        .expect("clé affichée")
        .trim()
        .to_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn eight_clients_on_two_channels_pass_the_load_test() {
    let client = tempfile::tempdir().unwrap();
    let key = public_key(client.path()).await;
    let config = Config::from_toml(&format!(
        "name = \"Charge\"\nmax_users = 20\ndefault_bitrate_kbps = 64\nadmins = [\"{key}\"]\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n"
    ))
    .unwrap();
    let data = tempfile::tempdir().unwrap();
    let server = start(ServerOptions::new(config, data.path().to_path_buf()))
        .await
        .unwrap();
    let output = cli(vec![
        "--data-dir".into(),
        client.path().display().to_string(),
        "loadtest".into(),
        server.local_addr().to_string(),
        "--clients".into(),
        "8".into(),
        "--channels".into(),
        "2".into(),
        "--speakers-per-channel".into(),
        "3".into(),
        "--seconds".into(),
        "3".into(),
        // Le serveur tourne dans ce processus de test.
        "--server-pid".into(),
        std::process::id().to_string(),
    ])
    .await;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert!(stdout.contains("Verdict : RÉUSSI"), "{stdout}");
    // 2 canaux de 4 : 3 locuteurs chacun, 150 trames mesurées par locuteur.
    assert!(stdout.contains("Clients : 8 dont 6 locuteurs"), "{stdout}");
    assert!(stdout.contains("0 mal attribuées"), "{stdout}");
    server.shutdown().await;
}
