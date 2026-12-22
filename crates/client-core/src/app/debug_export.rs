//! Debug export (F148): a `disvoice-debug-YYYYMMDD-HHMMSS.zip` archive
//! with the client's log files and a `resume.txt`. The name and the
//! summary are built here by pure functions; writing the
//! archive ([`write_archive`]) is a blocking call, made outside Tokio
//! tasks.
//!
//! Nothing secret goes in (F132): the summary reads only the build,
//! the system, the devices, the audio settings and the list of
//! servers (address, nickname, state), and the archive receives only the files
//! named by the caller, never the identity key nor the saved
//! passwords.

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
use crate::audio::{DeviceChoice, DeviceInfo, Toggle};
use crate::i18n::Lang;
use crate::input::{InputBinding, KeyboardStyle, ShortcutAction};

/// Name of the summary in the archive.
pub(crate) const SUMMARY_FILE: &str = "resume.txt";

/// Server of the list, as the summary describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerLine {
    pub(crate) address: String,
    pub(crate) nickname: String,
    /// Connection state in plain words.
    pub(crate) status: String,
}

/// Export requested by the model; the engine adds the devices,
/// the time and the log files.
#[derive(Debug, Clone)]
pub(crate) struct ExportRequest {
    /// Dossier choisi.
    pub(crate) dir: PathBuf,
    pub(crate) about: AboutInfo,
    pub(crate) prefs: AudioPrefs,
    pub(crate) servers: Vec<ServerLine>,
    /// Time zone of the name's timestamp.
    pub(crate) zone: TimeZoneChoice,
}

/// Audio devices enumerated at the time of the export, or the error.
pub(crate) type DeviceLists = Result<(Vec<DeviceInfo>, Vec<DeviceInfo>), String>;

/// What the summary describes.
pub(crate) struct Report<'a> {
    pub(crate) about: &'a AboutInfo,
    pub(crate) devices: &'a DeviceLists,
    pub(crate) prefs: &'a AudioPrefs,
    pub(crate) servers: &'a [ServerLine],
}

/// Name of the archive for this `YYYYMMDD-HHMMSS` timestamp.
pub(crate) fn file_name(stamp: &str) -> String {
    format!("disvoice-debug-{stamp}.zip")
}

/// Text of the `resume.txt`.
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
    for (label, value) in sound_lines(prefs).into_iter().chain(key_lines(prefs)) {
        // Writing to a `String` cannot fail.
        let _ = writeln!(text, "  {label} : {value}");
    }
    text
}

/// Devices, activation mode and sound settings.
fn sound_lines(prefs: &AudioPrefs) -> [(&'static str, String); 9] {
    let audio = &prefs.audio;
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
        ("Sons d'interface", yes_no(prefs.cues.enabled())),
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

/// Push-to-talk and priority speaker keys, and microphone and headset shortcuts.
fn key_lines(prefs: &AudioPrefs) -> [(&'static str, String); 4] {
    let style = KeyboardStyle::current();
    let shortcut = |action| {
        prefs
            .shortcuts
            .get(action)
            .map_or_else(|| "aucun".to_owned(), |shortcut| shortcut.label(style))
    };
    let key = |key: &Option<InputBinding>| {
        key.as_ref()
            .map_or_else(|| "aucune".to_owned(), InputBinding::label)
    };
    [
        ("Touche de push-to-talk", key(&prefs.push_to_talk)),
        ("Touche de parole prioritaire", key(&prefs.priority_speaker)),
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

/// Writes the archive `target` (which must not exist) with the files
/// `logs`, under their name alone, and the summary. On failure, the started
/// archive is removed. Blocking call.
pub(crate) fn write_archive(target: &Path, logs: &[PathBuf], summary: &str) -> std::io::Result<()> {
    let file = File::create_new(target)?;
    let result = fill(file, logs, summary);
    if result.is_err() {
        // Incomplete archive: nothing to keep; the original error matters.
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
