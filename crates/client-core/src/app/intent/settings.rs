//! Tabs of the settings page, interface sounds, closed microphone alert and
//! log filter.

use crate::audio::{CueCategory, CueKind};
use crate::i18n::{Lang, SettingsLabel};

/// Tab of the settings page (F61, F142, F147, F161, F186).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    /// Audio and microphone (F62, F146).
    Audio,
    /// Push-to-talk and microphone and headset shortcuts (F142).
    Shortcuts,
    /// The system's notifications, the default level and the boxes of
    /// F341, F345, F216 (F349).
    Notifications,
    /// Theme and language (F161, F186).
    Appearance,
    /// My profile on a connected server, my status, the automatic absence
    /// and the identity export and import (F63, F288, F293 to F305).
    Profile,
    /// Version, license, system, data folder and log
    /// export (F147, F148); hidden logs (F149).
    About,
}

impl SettingsTab {
    /// All the tabs, in display order: "Notifications" between
    /// "Shortcuts" and "Appearance", "About" last (F61).
    pub const ALL: [SettingsTab; 6] = [
        SettingsTab::Audio,
        SettingsTab::Shortcuts,
        SettingsTab::Notifications,
        SettingsTab::Appearance,
        SettingsTab::Profile,
        SettingsTab::About,
    ];

    /// Label of the tab in the interface language.
    pub fn text(self, lang: Lang) -> &'static str {
        SettingsLabel::Tab(self).text(lang)
    }
}

/// Log level filter (F64): minimum level displayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LogLevelFilter {
    /// All the lines, debugging details included.
    #[default]
    All,
    /// Information, warnings and errors.
    Info,
    /// Warnings and errors.
    Warn,
    /// Erreurs seules.
    Error,
}

impl LogLevelFilter {
    /// All the filters, in display order.
    pub const ALL: [LogLevelFilter; 4] = [
        LogLevelFilter::All,
        LogLevelFilter::Info,
        LogLevelFilter::Warn,
        LogLevelFilter::Error,
    ];

    /// Label of the filter in the interface language.
    pub fn text(self, lang: Lang) -> &'static str {
        SettingsLabel::LogFilter(self).text(lang)
    }
}

/// Interface sounds of the "Audio and microphone" tab (F60, F357 to
/// F359).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CueIntent {
    /// Checks or unchecks "Interface sounds" (F60).
    ToggleAll,
    /// Switch of a category (F358).
    ToggleCategory(CueCategory),
    /// Switch of a sound (F357).
    ToggleCue(CueKind),
    /// "Listen": plays the sound once, whatever the switches and the
    /// status (F359).
    Listen(CueKind),
}

/// Closed microphone alert of the "Audio and microphone" tab (F446).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnheardIntent {
    /// Checks or unchecks "Closed microphone alert".
    ToggleAlert,
    /// Checks or unchecks "Also with push-to-talk".
    TogglePushToTalk,
}
