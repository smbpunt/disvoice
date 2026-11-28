//! Onglet « Journaux » de bout en bout (F64) : le moteur relit la fin du
//! vrai fichier des journaux du dossier du client tant que l'onglet est
//! ouvert, et seulement alors.

use std::io::Write as _;
use std::path::Path;

use super::Client;
use crate::app::intent::{Intent, LogLevelFilter, SettingsTab};
use crate::app::view::{AppView, LogsView, ModalView, SettingsView};
use crate::logs::log_file;

fn logs_view(view: &AppView) -> Option<&LogsView> {
    match &view.modal {
        Some(ModalView::Settings(settings)) => match &**settings {
            SettingsView::Logs(logs) => Some(logs),
            SettingsView::Audio(_) | SettingsView::Identity(_) => None,
        },
        _ => None,
    }
}

/// Texte des lignes affichées, la plus récente en tête.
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
        .expect("écriture des journaux de test");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn logs_tab_follows_the_growing_file() {
    let mut client = Client::launch().await;
    let file = log_file(client.dir.path());
    append(
        &file,
        "2026-11-28T10:00:00Z  INFO test: avant l'ouverture\n",
    );

    client.send(Intent::OpenSettings);
    client.send(Intent::ShowSettingsTab(SettingsTab::Logs));
    client
        .wait("ligne déjà présente", |view| {
            texts(view) == ["2026-11-28T10:00:00Z  INFO test: avant l'ouverture"]
        })
        .await;

    // Le fichier grossit pendant que l'onglet est ouvert ; une ligne pas
    // encore terminée n'est pas affichée.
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
        .wait("filtre appliqué", |view| texts(view).len() == 2)
        .await;

    // Onglet fermé puis rouvert : la lecture repart de la fin du fichier.
    client.send(Intent::ShowSettingsTab(SettingsTab::Audio));
    client
        .wait("onglet audio", |view| logs_view(view).is_none())
        .await;
    append(&file, "2026-11-28T10:00:03Z  INFO test: onglet fermé\n");
    client.send(Intent::ShowSettingsTab(SettingsTab::Logs));
    client
        .wait("toutes les lignes relues", |view| {
            texts(view).first().map(String::as_str)
                == Some("2026-11-28T10:00:03Z  INFO test: onglet fermé")
                && texts(view).len() == 4
        })
        .await;

    client.shutdown().await;
}
