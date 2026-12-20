//! Logs and "About" end to end: the log view, opened
//! by the triple click on the version (F149), reads back the end of the real log file
//! as long as it is displayed, and only then (F64);
//! the export writes in the chosen folder an archive with the logs and
//! the summary, without identity key or password (F148, F132).

use std::io::Write as _;
use std::path::Path;

use disvoice_protocol::{Nickname, ServerPassword};

use super::Client;
use crate::address::ServerAddress;
use crate::app::audio_prefs::AudioPrefs;
use crate::app::debug_export::SUMMARY_FILE;
use crate::app::debug_export::tests::entries;
use crate::app::intent::{Intent, LogLevelFilter, SettingsTab};
use crate::app::view::{AboutView, AppView, ExportStatus, LogsView, ModalView, SettingsView};
use crate::identity::IDENTITY_FILE;
use crate::logs::log_file;
use crate::passwords::{PASSWORD_FILE, PasswordEvent, SavedPasswords};
use crate::server_list::{SavedServer, ServerList};

fn about(view: &AppView) -> Option<&AboutView> {
    match &view.modal {
        Some(ModalView::Settings(settings)) => match &**settings {
            SettingsView::About(about) => Some(about),
            SettingsView::Audio(_)
            | SettingsView::Shortcuts(_)
            | SettingsView::Notifications(_)
            | SettingsView::Appearance(_)
            | SettingsView::Profile(_) => None,
        },
        _ => None,
    }
}

fn logs_view(view: &AppView) -> Option<&LogsView> {
    about(view)?.logs.as_ref()
}

/// Text of the displayed lines, the most recent first.
fn texts(view: &AppView) -> Vec<String> {
    logs_view(view).map_or_else(Vec::new, |logs| {
        logs.lines.iter().map(|line| line.text.clone()).collect()
    })
}

fn append(path: &Path, text: &str) {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .expect("writing the test logs");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_hidden_logs_view_follows_the_growing_file() {
    let mut client = Client::launch().await;
    let file = log_file(client.dir.path());
    append(
        &file,
        "2026-11-28T10:00:00Z  INFO test: avant l'ouverture\n",
    );

    client.send(Intent::OpenSettings);
    client.send(Intent::ShowSettingsTab(SettingsTab::About));
    client.send(Intent::ClickVersion(3));
    client
        .wait("line already present", |view| {
            texts(view) == ["2026-11-28T10:00:00Z  INFO test: avant l'ouverture"]
        })
        .await;

    // The file grows while the view is open; a line not
    // yet finished is not displayed.
    append(
        &file,
        "2026-11-28T10:00:01Z  WARN test: avertissement\n2026-11-28T10:00:02Z ERROR te",
    );
    client
        .wait("avertissement lu", |view| texts(view).len() == 2)
        .await;
    append(&file, "st: erreur\n");
    let view = client
        .wait("erreur lue", |view| texts(view).len() == 3)
        .await;
    assert_eq!(texts(&view)[0], "2026-11-28T10:00:02Z ERROR test: erreur");

    client.send(Intent::FilterLogs(LogLevelFilter::Warn));
    client
        .wait("filter applied", |view| texts(view).len() == 2)
        .await;

    // Tab left then reopened: the view stays open and the reading
    // restarts from the end of the file.
    client.send(Intent::ShowSettingsTab(SettingsTab::Audio));
    client
        .wait("onglet audio", |view| about(view).is_none())
        .await;
    append(&file, "2026-11-28T10:00:03Z  INFO test: onglet fermé\n");
    client.send(Intent::ShowSettingsTab(SettingsTab::About));
    client
        .wait("all lines read back", |view| {
            texts(view).first().map(String::as_str)
                == Some("2026-11-28T10:00:03Z  INFO test: onglet fermé")
                && texts(view).len() == 4
        })
        .await;

    client.shutdown().await;
}

/// Password kept in the test folder (F130), which must never
/// come out in the export.
const SECRET: &str = "motdepasse-tres-secret";

/// Data folder with a registered server and its kept
/// password, and a log set aside at the previous launch.
fn prepared_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let address: ServerAddress = "127.0.0.1:1".parse().expect("adresse");
    let mut list = ServerList::default();
    list.add(SavedServer {
        address: address.clone(),
        nickname: Nickname::new("alice").expect("pseudo"),
    });
    list.save(dir.path()).expect("server list");
    let password = ServerPassword::new(SECRET).expect("mot de passe");
    let mut passwords = SavedPasswords::empty(dir.path());
    passwords.apply(&address, PasswordEvent::Changed(Some(&password)));
    passwords.save().expect("kept passwords");
    std::fs::write(
        dir.path().join("disvoice.log.1"),
        "2026-12-04T09:00:00Z  INFO test: lancement précédent\n",
    )
    .expect("previous log");
    dir
}

/// F148: the archive written in the chosen folder contains the logs and
/// `resume.txt` (with the server), neither `identity.json`, nor
/// `passwords.json`, nor the value of the kept password (F132); the
/// path is displayed under the button.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_export_holds_logs_and_summary_without_secrets() {
    let mut client = Client::launch_in(prepared_dir(), AudioPrefs::default(), None, None).await;
    assert!(client.dir.path().join(IDENTITY_FILE).is_file());
    assert!(client.dir.path().join(PASSWORD_FILE).is_file());
    append(
        &log_file(client.dir.path()),
        "2026-12-05T10:00:00Z  INFO test: avant l'export\n",
    );
    let target = tempfile::tempdir().expect("dossier choisi");
    client.send(Intent::OpenSettings);
    client.send(Intent::ShowSettingsTab(SettingsTab::About));
    client.send(Intent::ExportLogs(target.path().to_path_buf()));
    let view = client
        .wait("archive written", |view| {
            about(view).is_some_and(|about| matches!(about.export.status, ExportStatus::Written(_)))
        })
        .await;
    let Some(ExportStatus::Written(written)) =
        about(&view).map(|about| about.export.status.clone())
    else {
        panic!("written path expected");
    };
    let archive = std::path::PathBuf::from(&written);
    assert_eq!(archive.parent(), Some(target.path()));
    let name = archive.file_name().and_then(|name| name.to_str()).unwrap();
    assert!(
        name.starts_with("disvoice-debug-") && name.ends_with(".zip") && name.len() == 34,
        "{name}"
    );

    let entries = entries(&archive);
    let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["disvoice.log.1", "disvoice.log", SUMMARY_FILE]);
    assert!(entries[1].1.contains("avant l'export"));
    let summary = &entries[2].1;
    assert!(summary.contains("127.0.0.1:1 · alice ·"), "{summary}");
    for (name, text) in &entries {
        assert!(!text.contains(SECRET), "password in {name}");
    }
    assert!(!names.contains(&IDENTITY_FILE) && !names.contains(&PASSWORD_FILE));
    client.shutdown().await;
}
