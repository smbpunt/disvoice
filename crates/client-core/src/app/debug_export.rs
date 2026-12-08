//! Export de débogage (F148) : une archive `disvoice-debug-AAAAMMJJ-HHMMSS.zip`
//! avec les fichiers de journaux du client et un `resume.txt`. Le nom et le
//! résumé sont construits ici par des fonctions pures ; l'écriture de
//! l'archive ([`write_archive`]) est un appel bloquant, fait hors des tâches
//! Tokio.
//!
//! Rien de secret n'y entre (F132) : le résumé ne lit que la construction,
//! le système, les périphériques, les réglages audio et la liste des
//! serveurs (adresse, pseudo, état), et l'archive ne reçoit que les fichiers
//! nommés par l'appelant, jamais la clé d'identité ni les mots de passe
//! gardés.

use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

use super::about::{AboutInfo, NAME};
use super::audio_prefs::AudioPrefs;
use super::intent::Slider;
use super::sliders;
use super::time::TimeZoneChoice;
use crate::audio::{AudioSettings, DeviceChoice, DeviceInfo, Toggle};
use crate::i18n::Lang;
use crate::input::{KeyboardStyle, ShortcutAction};

/// Nom du résumé dans l'archive.
pub(crate) const SUMMARY_FILE: &str = "resume.txt";

/// Serveur de la liste, tel que le résumé le décrit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerLine {
    pub(crate) address: String,
    pub(crate) nickname: String,
    /// État de la connexion en toutes lettres.
    pub(crate) status: String,
}

/// Export demandé par le modèle ; le moteur y ajoute les périphériques,
/// l'heure et les fichiers de journaux.
#[derive(Debug, Clone)]
pub(crate) struct ExportRequest {
    /// Dossier choisi.
    pub(crate) dir: PathBuf,
    pub(crate) about: AboutInfo,
    pub(crate) prefs: AudioPrefs,
    pub(crate) servers: Vec<ServerLine>,
    /// Fuseau de l'horodatage du nom.
    pub(crate) zone: TimeZoneChoice,
}

/// Périphériques audio énumérés au moment de l'export, ou l'erreur.
pub(crate) type DeviceLists = Result<(Vec<DeviceInfo>, Vec<DeviceInfo>), String>;

/// Ce que décrit le résumé.
pub(crate) struct Report<'a> {
    pub(crate) about: &'a AboutInfo,
    pub(crate) devices: &'a DeviceLists,
    pub(crate) prefs: &'a AudioPrefs,
    pub(crate) servers: &'a [ServerLine],
}

/// Nom de l'archive pour cet horodatage `AAAAMMJJ-HHMMSS`.
pub(crate) fn file_name(stamp: &str) -> String {
    format!("disvoice-debug-{stamp}.zip")
}

/// Texte du `resume.txt`.
pub(crate) fn summary(report: &Report<'_>) -> String {
    let mut text = header(report.about);
    text.push('\n');
    text.push_str(&devices(report.devices));
    text.push('\n');
    text.push_str(&audio(report.prefs));
    text.push('\n');
    text.push_str(&servers(report.servers));
    text
}

fn header(about: &AboutInfo) -> String {
    let build = &about.build;
    let system = &about.system;
    format!(
        "{NAME} {}\nCommit : {}\nDate de construction : {}\nSystème : {} {}\n\
         Architecture : {}\n",
        build.version,
        build.commit,
        build.built_at,
        system.name,
        system.version.as_deref().unwrap_or("(version inconnue)"),
        system.arch,
    )
}

fn devices(devices: &DeviceLists) -> String {
    let names = |list: &[DeviceInfo]| -> String {
        if list.is_empty() {
            return "(aucun)".to_owned();
        }
        let names: Vec<String> = list
            .iter()
            .map(|device| format!("{} ({})", device.name, device.id))
            .collect();
        names.join(", ")
    };
    match devices {
        Ok((inputs, outputs)) => format!(
            "Périphériques audio\n  Micros : {}\n  Sorties : {}\n",
            names(inputs),
            names(outputs)
        ),
        Err(error) => format!("Périphériques audio\n  Énumération impossible : {error}\n"),
    }
}

fn audio(prefs: &AudioPrefs) -> String {
    let mut text = String::from("Réglages audio\n");
    for (label, value) in sound_lines(&prefs.audio)
        .into_iter()
        .chain(key_lines(prefs))
    {
        // Écrire dans une `String` ne peut pas échouer.
        let _ = writeln!(text, "  {label} : {value}");
    }
    text
}

/// Périphériques, mode d'activation et réglages du son.
fn sound_lines(audio: &AudioSettings) -> [(&'static str, String); 9] {
    let choice = |choice: &DeviceChoice| match choice {
        DeviceChoice::SystemDefault => "Par défaut du système".to_owned(),
        DeviceChoice::Device(id) => id.clone(),
    };
    [
        ("Micro", choice(&audio.input)),
        ("Sortie", choice(&audio.output)),
        ("Mode d'activation", audio.activation.label().to_owned()),
        (
            "Seuil",
            sliders::text_in(Slider::Threshold, audio.threshold.dbfs(), Lang::Fr),
        ),
        (
            "Gain",
            sliders::text_in(Slider::Gain, audio.gain.db(), Lang::Fr),
        ),
        (
            "Réduction de bruit",
            audio.noise_reduction.label().to_owned(),
        ),
        ("Annulation d'écho", yes_no(audio.echo_cancellation)),
        ("Sons d'interface", yes_no(audio.cues)),
        (
            "Volume des sons",
            sliders::text_in(
                Slider::CueVolume,
                f32::from(audio.cue_volume.percent()),
                Lang::Fr,
            ),
        ),
    ]
}

/// Touche de push-to-talk et raccourcis du micro et du casque.
fn key_lines(prefs: &AudioPrefs) -> [(&'static str, String); 3] {
    let style = KeyboardStyle::current();
    let shortcut = |action| {
        prefs
            .shortcuts
            .get(action)
            .map_or_else(|| "aucun".to_owned(), |shortcut| shortcut.label(style))
    };
    [
        (
            "Touche de push-to-talk",
            prefs
                .push_to_talk
                .as_ref()
                .map_or_else(|| "aucune".to_owned(), |key| key.label()),
        ),
        ("Raccourci du micro", shortcut(ShortcutAction::ToggleMic)),
        (
            "Raccourci du casque",
            shortcut(ShortcutAction::ToggleDeafen),
        ),
    ]
}

fn yes_no(toggle: Toggle) -> String {
    match toggle {
        Toggle::On => "oui",
        Toggle::Off => "non",
    }
    .to_owned()
}

fn servers(servers: &[ServerLine]) -> String {
    let mut text = String::from("Serveurs\n");
    if servers.is_empty() {
        text.push_str("  (aucun)\n");
    }
    for server in servers {
        let _ = writeln!(
            text,
            "  {} · {} · {}",
            server.address, server.nickname, server.status
        );
    }
    text
}

/// Écrit l'archive `target` (qui ne doit pas exister) avec les fichiers
/// `logs`, sous leur seul nom, et le résumé. En cas d'échec, l'archive
/// commencée est retirée. Appel bloquant.
pub(crate) fn write_archive(target: &Path, logs: &[PathBuf], summary: &str) -> std::io::Result<()> {
    let file = File::create_new(target)?;
    let result = fill(file, logs, summary);
    if result.is_err() {
        // Archive incomplète : rien à garder ; l'erreur d'origine compte.
        let _ = std::fs::remove_file(target);
    }
    result
}

fn fill(file: File, logs: &[PathBuf], summary: &str) -> std::io::Result<()> {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut archive = ZipWriter::new(file);
    for path in logs {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let mut source = File::open(path)?;
        archive.start_file(name, options).map_err(zip_error)?;
        std::io::copy(&mut source, &mut archive)?;
    }
    archive
        .start_file(SUMMARY_FILE, options)
        .map_err(zip_error)?;
    archive.write_all(summary.as_bytes())?;
    archive.finish().map_err(zip_error)?;
    Ok(())
}

fn zip_error(error: zip::result::ZipError) -> std::io::Error {
    std::io::Error::other(error)
}

#[cfg(test)]
pub(crate) mod tests;
