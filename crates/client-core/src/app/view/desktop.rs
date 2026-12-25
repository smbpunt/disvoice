//! What the interface needs of the window's life (F350, F355, F356), and
//! the settings of the "Appearance" tab that touch the system, greyed
//! where the system does not offer them (F129 extended).

use super::super::desktop::{CloseAction, close_action, shows_at_launch};
use super::super::intent::{DesktopIntent, Intent};
use super::super::interface_prefs::{CloseToTray, StartMinimized};
use super::super::model::AppModel;
use crate::desktop::{AutostartError, MotionPreference};
use crate::i18n::DesktopLabel;

/// The window's life, as the interface applies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesktopView {
    /// What the close button does (F350).
    pub close: CloseAction,
    /// Whether the window shows at launch (F355): read once, before it
    /// opens.
    pub show_at_launch: bool,
    /// Every server is disconnected after "Quit": the interface ends
    /// (F356).
    pub quit: bool,
    /// The system's request for fewer animations (F497).
    pub motion: MotionPreference,
}

/// A checkbox that the system may not allow (F129 extended).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingToggleView {
    /// Checkbox label.
    pub label: String,
    /// Ticked.
    pub on: bool,
    /// Can be clicked; greyed otherwise.
    pub enabled: bool,
    /// "Unavailable on this system.", under a setting the system does not
    /// offer, or the system's refusal of the last change.
    pub note: Option<String>,
    /// Click action.
    pub intent: Intent,
}

/// The window settings of the "Appearance" tab (F350, F355).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopSettingsView {
    /// "The close button minimizes to the notification area".
    pub close_to_tray: SettingToggleView,
    /// "Launch Disvoice at session start": the system's state.
    pub autostart: SettingToggleView,
    /// "Start minimized", under the previous one.
    pub start_minimized: SettingToggleView,
}

pub(super) fn view(model: &AppModel) -> DesktopView {
    let desktop = &model.desktop;
    DesktopView {
        close: close_action(model.interface.close_to_tray, desktop.tray),
        show_at_launch: shows_at_launch(
            desktop.launch,
            model.interface.start_minimized,
            desktop.tray,
        ),
        quit: model.has_quit(),
        motion: desktop.motion,
    }
}

pub(super) fn settings(model: &AppModel) -> DesktopSettingsView {
    let lang = model.lang();
    let desktop = &model.desktop;
    let unavailable =
        |available: bool| (!available).then(|| DesktopLabel::Unavailable.text(lang).to_owned());
    let toggle = |label: DesktopLabel, on, enabled, intent| SettingToggleView {
        label: label.text(lang).to_owned(),
        on,
        enabled,
        note: None,
        intent: Intent::Desktop(intent),
    };
    DesktopSettingsView {
        close_to_tray: SettingToggleView {
            note: unavailable(desktop.tray),
            ..toggle(
                DesktopLabel::CloseToTray,
                desktop.tray && model.interface.close_to_tray == CloseToTray::On,
                desktop.tray,
                DesktopIntent::ToggleCloseToTray,
            )
        },
        autostart: SettingToggleView {
            note: unavailable(desktop.autostart_available).or_else(|| {
                desktop.autostart_failed.as_ref().map(|error| {
                    let label = match error {
                        AutostartError::Unavailable => DesktopLabel::Unavailable,
                        AutostartError::System(_) => DesktopLabel::Refused,
                    };
                    label.text(lang).to_owned()
                })
            }),
            ..toggle(
                DesktopLabel::Autostart,
                desktop.autostart_available && desktop.autostart == Some(true),
                desktop.autostart_available && desktop.autostart.is_some(),
                DesktopIntent::ToggleAutostart,
            )
        },
        start_minimized: SettingToggleView {
            note: unavailable(desktop.tray),
            ..toggle(
                DesktopLabel::StartMinimized,
                model.interface.start_minimized == StartMinimized::On,
                model.start_minimized_allowed(),
                DesktopIntent::ToggleStartMinimized,
            )
        },
    }
}
