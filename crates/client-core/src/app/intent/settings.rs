//! Tabs of the settings page and log filter.

use crate::i18n::{Lang, SettingsLabel};

/// Tab of the settings page (F61, F142, F147, F161, F186).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    /// Audio and microphone (F62, F146).
    Audio,
    /// Push-to-talk and microphone and headset shortcuts (F142).
    Shortcuts,
    /// Theme and language (F161, F186).
    Appearance,
    /// Identity export and import (F63).
    Identity,
    /// Version, license, system, data folder and log
    /// export (F147, F148); hidden logs (F149).
    About,
}

impl SettingsTab {
    /// All the tabs, in display order: "Appearance" between
    /// "Shortcuts" and "Identity", "About" last (F61).
    pub const ALL: [SettingsTab; 5] = [
        SettingsTab::Audio,
        SettingsTab::Shortcuts,
        SettingsTab::Appearance,
        SettingsTab::Identity,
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
