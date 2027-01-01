//! The window and the desktop integration, pure logic (F350 to F356):
//! what the close button does, whether the window shows at launch, the
//! icon's menu and what each of its entries sends, the badge. Nothing
//! here calls the system: the traits of [`crate::desktop`] do, driven by
//! the engine.

use disvoice_protocol::Status;

use super::home::Activity;
use super::intent::{DesktopIntent, Intent, ProfileIntent};
use super::interface_prefs::{CloseToTray, StartMinimized};
use super::model::STATUSES;
use crate::desktop::{Badge, LaunchOrigin, TrayAction, TrayEntry, TrayMenu};
use crate::i18n::{DesktopLabel, Lang, PresenceLabel};

/// What the close button of the main window does (F350).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CloseAction {
    /// The window is hidden; the client stays connected, the call and the
    /// share go on.
    Hide,
    /// The client quits (F356).
    Quit,
}

/// The close button hides when the box is checked and the system has the
/// icon to bring the window back; otherwise it quits (F350, A5).
pub(crate) fn close_action(setting: CloseToTray, tray: bool) -> CloseAction {
    match setting {
        CloseToTray::On if tray => CloseAction::Hide,
        CloseToTray::On | CloseToTray::Off => CloseAction::Quit,
    }
}

/// Whether the window shows at launch: always, except for a launch by the
/// session with "Start minimized" checked on a system that has the icon
/// (F355).
pub(crate) fn shows_at_launch(origin: LaunchOrigin, setting: StartMinimized, tray: bool) -> bool {
    match (origin, setting) {
        (LaunchOrigin::Session, StartMinimized::On) => !tray,
        (LaunchOrigin::User, StartMinimized::On | StartMinimized::Off)
        | (LaunchOrigin::Session, StartMinimized::Off) => true,
    }
}

/// What the menu needs to know of my microphone and sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MenuVoice {
    /// The microphone transmits nothing (by me, by the sound muted, by
    /// an admin, or where I only listen).
    pub(crate) mic_muted: bool,
    /// The sound is muted.
    pub(crate) deafened: bool,
    /// An admin muted my microphone, or I only listen: its entry cannot be
    /// chosen.
    pub(crate) mic_locked: bool,
}

/// The icon's menu (F352): "Open Disvoice"; the microphone and the sound,
/// worded by their state; the four statuses, mine checked; "Quit".
pub(crate) fn tray_menu(lang: Lang, voice: MenuVoice, status: Status) -> TrayMenu {
    let entry = |label: DesktopLabel, action| TrayEntry {
        label: label.text(lang).to_owned(),
        action,
        checked: false,
        enabled: true,
    };
    let mic = if voice.mic_muted {
        DesktopLabel::UnmuteMic
    } else {
        DesktopLabel::MuteMic
    };
    let sound = if voice.deafened {
        DesktopLabel::UnmuteSound
    } else {
        DesktopLabel::MuteSound
    };
    let statuses = STATUSES
        .into_iter()
        .map(|choice| TrayEntry {
            label: PresenceLabel::Status(choice).text(lang).to_owned(),
            action: TrayAction::Status(choice),
            checked: choice == status,
            enabled: true,
        })
        .collect();
    TrayMenu {
        groups: vec![
            vec![entry(DesktopLabel::Open, TrayAction::Open)],
            vec![
                TrayEntry {
                    enabled: !voice.mic_locked,
                    ..entry(mic, TrayAction::ToggleMic)
                },
                entry(sound, TrayAction::ToggleDeafen),
            ],
            statuses,
            vec![entry(DesktopLabel::Quit, TrayAction::Quit)],
        ],
    }
}

/// What a click on the icon or a menu entry sends to the engine (F352).
/// `None` for "Open Disvoice" and the click on the icon: the interface
/// brings the window back itself (F353).
pub fn tray_intent(action: TrayAction) -> Option<Intent> {
    match action {
        TrayAction::Open => None,
        TrayAction::Quit => Some(Intent::Quit),
        TrayAction::ToggleMic | TrayAction::ToggleDeafen | TrayAction::Status(_) => {
            Some(Intent::Desktop(DesktopIntent::Tray(action)))
        }
    }
}

/// The action of the client's button that a menu entry stands for (F352);
/// `None` for the entries the model does not handle as a button.
pub(crate) fn button_intent(action: TrayAction) -> Option<Intent> {
    match action {
        TrayAction::Open | TrayAction::Quit => None,
        TrayAction::ToggleMic => Some(Intent::ToggleMic),
        TrayAction::ToggleDeafen => Some(Intent::ToggleDeafen),
        TrayAction::Status(status) => Some(Intent::Profile(ProfileIntent::ChooseStatus(status))),
    }
}

/// The badge for the unreads of every connected server (F354): personal
/// mentions and replies (private messages count with them), then any
/// unread.
pub(crate) fn badge(total: Activity) -> Badge {
    Badge::of(total.personal, total.unread)
}

#[cfg(test)]
mod tests;
