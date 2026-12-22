//! Archive name, summary content and written archive (F148), without
//! secrets (F132).

use std::io::Read as _;

use super::*;
use crate::app::about::{BuildInfo, SystemInfo};
use crate::audio::{Activation, InputBinding, MouseButton};

fn about() -> AboutInfo {
    AboutInfo {
        build: BuildInfo {
            version: "0.3.0-beta.1".to_owned(),
            commit: "abc1234".to_owned(),
            built_at: "2026-12-05 10:00 UTC".to_owned(),
        },
        system: SystemInfo {
            name: "macOS".to_owned(),
            version: Some("15.2".to_owned()),
            arch: "aarch64".to_owned(),
        },
    }
}

fn servers() -> Vec<ServerLine> {
    vec![
        ServerLine {
            address: "voix.example.org:7777".to_owned(),
            nickname: "alice".to_owned(),
            status: "Connecté".to_owned(),
        },
        ServerLine {
            address: "autre.example.org".to_owned(),
            nickname: "bob".to_owned(),
            status: "Connexion…".to_owned(),
        },
    ]
}

/// F148: the name carries the date and time to the second.
#[test]
fn the_archive_name_has_the_date_and_time() {
    assert_eq!(
        file_name("20261205-143007"),
        "disvoice-debug-20261205-143007.zip"
    );
}

/// F148: version, commit, build date, system, architecture,
/// devices, audio settings and servers (address, nickname, state).
#[test]
fn the_summary_describes_build_system_audio_and_servers() {
    let mut prefs = AudioPrefs::default();
    prefs.audio.activation = Activation::PushToTalk;
    prefs.push_to_talk = Some(InputBinding::Mouse(MouseButton::Back));
    let devices: DeviceLists = Ok((
        vec![DeviceInfo {
            id: "CoreAudio:micro".to_owned(),
            name: "Micro USB".to_owned(),
        }],
        Vec::new(),
    ));
    let servers = servers();
    let about = about();
    let text = summary(&Report {
        about: &about,
        devices: &devices,
        prefs: &prefs,
        servers: &servers,
    });
    for expected in [
        "Disvoice 0.3.0-beta.1",
        "Commit : abc1234",
        "Date de construction : 2026-12-05 10:00 UTC",
        "Système : macOS 15.2",
        "Architecture : aarch64",
        "Micros : Micro USB (CoreAudio:micro)",
        "Sorties : (aucun)",
        "Mode d'activation : Push-to-talk",
        "Touche de push-to-talk : Souris : précédent",
        "Touche de parole prioritaire : aucune",
        "Micro : Par défaut du système",
        "voix.example.org:7777 · alice · Connecté",
        "autre.example.org · bob · Connexion…",
    ] {
        assert!(
            text.contains(expected),
            "« {expected} » absent de :\n{text}"
        );
    }
    let failed: DeviceLists = Err("accès refusé".to_owned());
    let text = summary(&Report {
        about: &about,
        devices: &failed,
        prefs: &prefs,
        servers: &[],
    });
    assert!(
        text.contains("Énumération impossible : accès refusé"),
        "{text}"
    );
    assert!(text.contains("Serveurs\n  (aucun)"), "{text}");
}

/// Names and contents of the entries of an archive.
pub(crate) fn entries(path: &Path) -> Vec<(String, String)> {
    let mut archive = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    (0..archive.len())
        .map(|index| {
            let mut entry = archive.by_index(index).unwrap();
            let mut text = String::new();
            entry.read_to_string(&mut text).unwrap();
            (entry.name().unwrap().into_owned(), text)
        })
        .collect()
}

/// F148: the archive contains the logs, under their name alone, and the
/// summary; an archive of the same name is not overwritten.
#[test]
fn the_archive_holds_the_logs_and_the_summary() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("disvoice.log");
    std::fs::write(&log, "2026-12-05T10:00:00Z  INFO a: ligne\n").unwrap();
    let target = dir.path().join(file_name("20261205-100000"));
    write_archive(&target, std::slice::from_ref(&log), "résumé").unwrap();
    assert_eq!(
        entries(&target),
        [
            (
                "disvoice.log".to_owned(),
                "2026-12-05T10:00:00Z  INFO a: ligne\n".to_owned()
            ),
            (SUMMARY_FILE.to_owned(), "résumé".to_owned()),
        ]
    );
    assert!(write_archive(&target, &[], "autre").is_err());
    assert_eq!(entries(&target).len(), 2, "existing archive kept");

    // Log vanished in the meantime: error, and no half archive.
    let missing = dir.path().join(file_name("20261205-100001"));
    assert!(write_archive(&missing, &[dir.path().join("absent.log")], "r").is_err());
    assert!(!missing.exists());
}
