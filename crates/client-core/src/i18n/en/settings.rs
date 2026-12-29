//! Page de réglages, en anglais.

use crate::app::{Disclosure, LogLevelFilter, SettingsTab, ThemeChoice};
use crate::i18n::LanguageChoice;
use crate::i18n::ThemeLabel;
use crate::i18n::settings::{SavedFile, SettingsLabel, SettingsPageLabel, SettingsText};
use crate::input::InputError;

pub(crate) fn label(label: SettingsLabel) -> &'static str {
    match label {
        SettingsLabel::Tab(choice) => tab(choice),
        SettingsLabel::LogFilter(choice) => log_filter(choice),
        SettingsLabel::AdvancedToggle(Disclosure::Collapsed) => "Show advanced settings",
        SettingsLabel::AdvancedToggle(Disclosure::Expanded) => "Hide advanced settings",
        SettingsLabel::ThemeTitle => "Theme",
        SettingsLabel::Theme(choice) => theme(choice),
        SettingsLabel::LanguageTitle => "Language",
        SettingsLabel::Language(choice) => language(choice),
        SettingsLabel::ThresholdSlider => "Voice activity threshold",
        SettingsLabel::GainSlider => "Mic gain",
        SettingsLabel::CueVolumeSlider => "Interface sounds volume",
        SettingsLabel::UserVolumeSlider => "Volume",
        SettingsLabel::AdvancedTooSlow => {
            "Advanced stopped: your computer could no longer keep up. Standard is used. \
             Close some applications, then click Advanced to try again."
        }
        SettingsLabel::AdvancedFailed => {
            "Advanced does not work on this computer at the moment. Standard is used. \
             Click Advanced to try again."
        }
        SettingsLabel::ChooseKey => "Choose a key: without one, the mic stays closed.",
        SettingsLabel::ChangeKey => "Change the key",
        SettingsLabel::MicTestStart => "Test my mic",
        SettingsLabel::MicTestIdleHint => {
            "Records up to 20 seconds, then plays it back with the chosen processing. \
             Nothing is sent."
        }
        SettingsLabel::MicTestStop => "Stop and play back",
        SettingsLabel::MicTestRecordingHint => "Recording: speak (20 seconds at most).",
        SettingsLabel::MicTestStopPlayback => "Stop playback",
        SettingsLabel::MicTestPlayingHint => "Playing back with the chosen processing.",
        SettingsLabel::SystemDefaultDevice => "System default",
        SettingsLabel::CaptureHint => "Press a key or a mouse button (Esc: cancel).",
        SettingsLabel::NoKey => "None",
        SettingsLabel::Pressing => "Press…",
        SettingsLabel::Modify => "Change",
        SettingsLabel::CombinationRefused => "A single key, without Ctrl, Shift, Alt or Cmd.",
        SettingsLabel::KeyRefused => "This key cannot be used for push-to-talk.",
        SettingsLabel::ExportLogs => "Export logs",
        SettingsLabel::TokenFormat => "The token is 32 hexadecimal characters",
        SettingsLabel::TokenRefused => "Invalid or already used token",
        SettingsLabel::PathMissing => "Enter the file path",
        SettingsLabel::PathNotAbsolute => "Enter a full path (e.g. /Users/me/identity.json)",
        SettingsLabel::IdentityImported => "Identity imported: reconnecting to servers",
    }
}

pub(crate) fn page(label: SettingsPageLabel) -> &'static str {
    match label {
        SettingsPageLabel::Title => "SETTINGS",
        SettingsPageLabel::CloseWithEscape => "Close (Esc)",
        SettingsPageLabel::OpenSystemSettings => "Open system settings",
        SettingsPageLabel::ClearShortcut => "Clear",
        SettingsPageLabel::LogsTitle => "Logs",
        SettingsPageLabel::LogsHint => {
            "Latest lines of the log file, updated while this tab is open."
        }
        SettingsPageLabel::CopyLogs => "Copy",
        SettingsPageLabel::OpenLogFile => "Open file",
        SettingsPageLabel::NoLogLine => "No lines yet.",
        SettingsPageLabel::OpenDataDir => "Open folder",
    }
}

fn tab(choice: SettingsTab) -> &'static str {
    match choice {
        SettingsTab::Audio => "Audio and mic",
        SettingsTab::Shortcuts => "Shortcuts",
        SettingsTab::Notifications => "Notifications",
        SettingsTab::Appearance => "Appearance",
        SettingsTab::Profile => "Profile",
        SettingsTab::About => "About",
    }
}

fn log_filter(choice: LogLevelFilter) -> &'static str {
    match choice {
        LogLevelFilter::All => "All",
        LogLevelFilter::Info => "Info",
        LogLevelFilter::Warn => "Warnings",
        LogLevelFilter::Error => "Errors",
    }
}

fn theme(choice: ThemeChoice) -> &'static str {
    match choice {
        ThemeChoice::System => "System",
        ThemeChoice::Light => "Light",
        ThemeChoice::Dark => "Dark",
        ThemeChoice::Neon => "Neon",
        ThemeChoice::BlackAndRed => "Black and Red",
        ThemeChoice::LightLines => "Light Lines",
        ThemeChoice::Imported(_) => super::themes::label(ThemeLabel::Unnamed),
    }
}

fn language(choice: LanguageChoice) -> &'static str {
    match choice {
        LanguageChoice::System => "System",
        LanguageChoice::Fr => "Français",
        LanguageChoice::En => "English",
    }
}

pub(crate) fn text(text: &SettingsText) -> String {
    match text {
        SettingsText::AbsentDevice(id) => format!("{id} (missing)"),
        SettingsText::ConfirmImport(path) => format!(
            "Importing {path} will replace your current identity. Unless you export it first, \
             it will be lost, along with your roles on each server. You will be reconnected."
        ),
        SettingsText::InputProblem(error) => input_problem(error),
        SettingsText::IdentityExported(path) => format!("Identity exported to {path}"),
        SettingsText::ExportFailed(error) => format!("Export failed: {error}"),
        SettingsText::ImportFailed(error) => format!("Import failed: {error}"),
        SettingsText::TokenFailed(reason) => format!("Admin token: {reason}"),
        SettingsText::PrefsReset(error) => format!("{error}: default settings used"),
        SettingsText::SaveFailed(file, error) => format!("{}: {error}", saved_file(*file)),
        SettingsText::LogsUnreadable(error) => format!("Log file unreadable: {error}"),
        SettingsText::LogsInterrupted(error) => {
            format!("Reading the logs was interrupted: {error}")
        }
        SettingsText::PushToTalkKey(key) => format!("Key: {key}"),
    }
}

fn saved_file(file: SavedFile) -> &'static str {
    match file {
        SavedFile::Servers => "Server list not saved",
        SavedFile::Audio => "Audio settings not saved",
        SavedFile::Interface => "Interface settings not saved",
        SavedFile::Library => "Server arrangement not saved",
        SavedFile::Notifications => "Notification settings not saved",
    }
}

/// Phrase unique qui explique un refus de l'écoute de la touche (F103).
fn input_problem(error: &InputError) -> String {
    let cause = match error {
        InputError::Unavailable => "keys cannot be read on this system",
        InputError::PermissionDenied => {
            return "Push-to-talk unavailable: the system does not allow Disvoice to read keys. \
                    Allow it in the system settings (Privacy & Security, Input Monitoring), then \
                    choose the key again. Voice activity still works."
                .to_owned();
        }
        InputError::InvalidKey => "invalid key, choose another one",
    };
    format!("Push-to-talk unavailable ({cause}). Voice activity still works.")
}
