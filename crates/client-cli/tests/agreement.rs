//! The agreement asked before a channel opens (F596, F609, F614, X212), from the
//! command line and against a real server: refused first, with what it would do
//! and a code; done with this code, and only for what was shown.

mod support;

use std::path::Path;

use disvoice_server::{Config, RunningServer, ServerOptions, start};
use support::{cli, run};
use tempfile::TempDir;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../server/tests/open_defaults.toml");

/// A server with a category for the admins, and the folder of its admin.
async fn server(data: &TempDir) -> (RunningServer, TempDir) {
    let config = Config::from_toml(&format!(
        "name = \"Test\"\nmax_users = 10\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [[categories]]\nname = \"Direction\"\nview = []\n\
         [[categories.channels]]\nname = \"notes\"\ntype = \"text\"\n\
         [[categories.channels]]\nname = \"comptes\"\ntype = \"text\"\n"
    ));
    let options = ServerOptions::new(config.unwrap(), data.path().to_path_buf());
    let server = start(options).await.unwrap();
    let admin = tempfile::tempdir().unwrap();
    let token = server.admin_token().unwrap().to_hex();
    let redeem = ["--token", token.as_str()];
    cli(admin.path(), &server, "redeem-admin-token", &redeem).await;
    (server, admin)
}

/// Runs a command that must be refused; what it printed, and the code to agree.
async fn asked(
    dir: &Path,
    server: &RunningServer,
    (command, rest): (&str, &[&str]),
) -> (String, String) {
    let output = run(dir, server, command, rest).await;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(!output.status.success(), "{stdout}");
    let code = stdout.split("--confirm ").nth(1).expect("a code");
    let code = code.trim().to_owned();
    (stdout, code)
}

/// `channels list` of the admin.
async fn listed(dir: &Path, server: &RunningServer) -> String {
    cli(dir, server, "channels", &["list"]).await
}

/// F609: a channel moved out of a closed category opens: nothing moves until it
/// is agreed to, and a code is only good for what it was given for.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_channel_that_opens_moves_once_agreed_to() {
    let data = tempfile::tempdir().unwrap();
    let (server, admin) = server(&data).await;
    let dir = admin.path();
    let before = listed(dir, &server).await;
    assert!(before.contains("[Direction #1] #2 notes"), "{before}");

    let notes = ["move-channel", "2", "0"];
    let (said, code) = asked(dir, &server, ("channels", &notes)).await;
    assert!(said.contains("#notes : admins seulement → "), "{said}");
    assert!(said.contains("Tout le monde"), "{said}");
    assert!(said.contains("Rien n'a été modifié"), "{said}");
    let comptes = ["move-channel", "3", "0", "--confirm", &code];
    let (said, _) = asked(dir, &server, ("channels", &comptes)).await;
    assert!(said.contains("#comptes : admins seulement → "), "{said}");
    assert_eq!(listed(dir, &server).await, before);

    let agreed = ["move-channel", "2", "0", "--confirm", &code];
    cli(dir, &server, "channels", &agreed).await;
    let after = listed(dir, &server).await;
    assert!(after.contains("[—] #2 notes"), "{after}");
    server.shutdown().await;
}

/// F609: a deleted category lets its channels out, all told at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_category_whose_channels_open_is_deleted_once_agreed_to() {
    let data = tempfile::tempdir().unwrap();
    let (server, admin) = server(&data).await;
    let dir = admin.path();
    let delete = ["delete-category", "1"];
    let (said, code) = asked(dir, &server, ("channels", &delete)).await;
    for channel in ["#notes", "#comptes"] {
        assert!(
            said.contains(&format!("{channel} : admins seulement → ")),
            "{said}"
        );
    }
    assert!(listed(dir, &server).await.contains("[Direction #1]"));
    let agreed = ["delete-category", "1", "--confirm", &code];
    cli(dir, &server, "channels", &agreed).await;
    assert!(!listed(dir, &server).await.contains("Direction"));
    server.shutdown().await;
}

/// F592 to F596: a role made, given, opened to a channel and deleted; who loses
/// a channel by it is told before.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_role_is_managed_from_the_command_line() {
    let data = tempfile::tempdir().unwrap();
    let (server, admin) = server(&data).await;
    let dir = admin.path();
    for command in [
        vec!["create", "Modo", "--color", "green", "--parent", "membre"],
        vec!["rename", "modo", "Gardiens"],
        vec!["set-color", "Gardiens", "pink"],
        vec!["allow", "Gardiens", "moderate-voice"],
        vec!["disallow", "Gardiens", "moderate-voice"],
        vec!["move", "Gardiens", "1"],
        vec!["set-parent", "Gardiens", "Tout le monde"],
        vec!["delete", "membre"],
    ] {
        cli(dir, &server, "roles", &command).await;
    }
    let roles = cli(dir, &server, "roles", &["list"]).await;
    assert!(roles.contains("#5 Gardiens\n"), "{roles}");
    assert!(!roles.contains("Membre"), "{roles}");
    let unknown = run(dir, &server, "roles", &["delete", "Fantôme"]).await;
    let stderr = String::from_utf8_lossy(&unknown.stderr).into_owned();
    assert!(stderr.contains("no role named \"Fantôme\""), "{stderr}");

    // Someone sees « notes » by this role alone.
    let config = tempfile::tempdir().unwrap();
    let file = config.path().join("voulu.toml");
    let path = file.to_str().unwrap();
    let got = run(dir, &server, "config", &["get", "--output", path]).await;
    let revision = String::from_utf8_lossy(&got.stderr).into_owned();
    let revision = revision.split("révision : ").nth(1).unwrap().trim();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\nview = []\n"), "{text}");
    std::fs::write(
        &file,
        text.replace("\nview = []\n", "\nview = [\"Gardiens\"]\n"),
    )
    .unwrap();
    let plan = ["plan", path, "--base-revision", revision];
    let plan = cli(dir, &server, "config", &plan).await;
    let opened =
        "[Expose] ouvre #notes à plus de rôles (avant : admins seulement ; après : Gardiens)";
    assert!(plan.contains(opened), "{plan}");
    let apply = ["apply", path, "--base-revision", revision];
    cli(dir, &server, "config", &apply).await;
    let clio = support::member(&server, "lou").await;
    let user = clio.welcome().user_id.to_string();
    cli(dir, &server, "roles", &["grant", "Gardiens", &user]).await;
    let (said, code) = asked(dir, &server, ("roles", &["delete", "Gardiens"])).await;
    assert!(said.contains("Membres qui perdent ce rôle : 1"), "{said}");
    assert!(
        said.contains("#notes : Gardiens → admins seulement"),
        "{said}"
    );
    cli(
        dir,
        &server,
        "roles",
        &["delete", "Gardiens", "--confirm", &code],
    )
    .await;
    assert!(
        !cli(dir, &server, "roles", &["list"])
            .await
            .contains("Gardiens")
    );
    server.shutdown().await;
}
