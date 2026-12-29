//! The window and the desktop integration in the model (F324, F350 to
//! F356): the window in the foreground or not, the settings of the
//! "Appearance" tab that touch the system, quitting, and what the icon
//! and the badge must show. The rules are pure functions of
//! [`crate::app::desktop`]; the engine calls the system.

use disvoice_protocol::SpeakingState;

use super::super::command::Command;
use super::super::desktop::{self as rules, MenuVoice};
use super::super::home::{self, Reach};
use super::super::intent::{DesktopIntent, SettingsTab};
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::{AppModel, server_muted};
use crate::desktop::{
    AutostartError, Badge, LaunchOrigin, MotionPreference, TrayAction, TrayLook, TrayMenu,
    TrayVoice,
};

/// Where quitting stands (F356).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quitting {
    /// The client runs.
    No,
    /// Asked: the engine leaves the voice and disconnects.
    Asked,
    /// Every server disconnected: the interface may end.
    Done,
}

/// What the model knows of the window and of the system.
#[derive(Debug, Clone)]
pub(crate) struct DesktopState {
    /// The main window is shown and active (F324), as the interface
    /// says; not before it says so.
    pub(crate) foreground: bool,
    /// The system has the icon near the clock (F351).
    pub(crate) tray: bool,
    /// The system can launch the client at session start (F355).
    pub(crate) autostart_available: bool,
    /// Last reading of that registration; `None` before the first.
    pub(crate) autostart: Option<bool>,
    /// The last change or reading of the registration failed: said next to
    /// the box (F129 extended).
    pub(crate) autostart_failed: Option<AutostartError>,
    /// How this run was started (F355).
    pub(crate) launch: LaunchOrigin,
    /// The system's request for fewer animations, as last read (F497).
    pub(crate) motion: MotionPreference,
    quitting: Quitting,
}

impl Default for DesktopState {
    fn default() -> Self {
        Self {
            foreground: false,
            tray: false,
            autostart_available: false,
            autostart: None,
            autostart_failed: None,
            launch: LaunchOrigin::User,
            motion: MotionPreference::Full,
            quitting: Quitting::No,
        }
    }
}

/// What the icon and the badge must show now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DesktopShown {
    pub(crate) look: TrayLook,
    pub(crate) menu: TrayMenu,
    pub(crate) badge: Badge,
}

impl AppModel {
    /// What the system offers, known at launch, and how the client was
    /// started.
    pub(crate) fn set_desktop(&mut self, tray: bool, autostart: bool, launch: LaunchOrigin) {
        self.desktop.tray = tray;
        self.desktop.autostart_available = autostart;
        self.desktop.launch = launch;
    }

    pub(super) fn desktop_intent(
        &mut self,
        action: DesktopIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            DesktopIntent::Foreground(active) => self.foreground(active, states),
            // The icon arrives late, or leaves (Windows): the close button
            // follows (F350).
            DesktopIntent::TrayAvailable(tray) => {
                self.desktop.tray = tray;
                Vec::new()
            }
            DesktopIntent::ToggleCloseToTray => {
                if !self.desktop.tray {
                    return Vec::new();
                }
                self.interface.close_to_tray = self.interface.close_to_tray.toggled();
                vec![Command::SaveInterface(self.interface.clone())]
            }
            DesktopIntent::ToggleAutostart => self.toggle_autostart(),
            DesktopIntent::Tray(TrayAction::Quit) => self.quit(states),
            // Straight to the button's action: no popup of the window
            // stops it (F352).
            DesktopIntent::Tray(action) => match rules::button_intent(action) {
                Some(intent) => self.dispatch(intent, states),
                None => Vec::new(),
            },
            DesktopIntent::ToggleStartMinimized => {
                if !self.start_minimized_allowed() {
                    return Vec::new();
                }
                self.interface.start_minimized = self.interface.start_minimized.toggled();
                vec![Command::SaveInterface(self.interface.clone())]
            }
        }
    }

    /// Back in the foreground, the displayed place is marked read (F324),
    /// and the registration read again if its box is on screen (F355).
    fn foreground(&mut self, active: bool, states: &dyn ServerStates) -> Vec<Command> {
        self.desktop.foreground = active;
        if !active {
            return Vec::new();
        }
        let mut commands = match self.current() {
            Some((server, channel)) => self.mark_current_read(server, channel, states),
            None => Vec::new(),
        };
        // What the system says may have changed meanwhile (F355, F348).
        match self.settings_tab_shown() {
            Some(SettingsTab::Appearance) => commands.extend(self.read_autostart()),
            Some(SettingsTab::Notifications) => {
                commands.extend(self.notifications_tab_opened());
            }
            Some(
                SettingsTab::Audio
                | SettingsTab::Shortcuts
                | SettingsTab::Profile
                | SettingsTab::About,
            )
            | None => {}
        }
        commands.extend(self.read_cameras_again());
        commands
    }

    fn settings_tab_shown(&self) -> Option<SettingsTab> {
        match &self.panel {
            Some(Panel::Settings(settings)) => Some(settings.tab()),
            Some(
                Panel::Admin(_)
                | Panel::Token(_)
                | Panel::MemberCard(_)
                | Panel::Music(_)
                | Panel::Group(_),
            )
            | None => None,
        }
    }

    /// Quits (F356): the voice is left, then the engine disconnects every
    /// server and tells the interface. Asked twice, once.
    pub(super) fn quit(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if self.desktop.quitting != Quitting::No {
            return Vec::new();
        }
        self.desktop.quitting = Quitting::Asked;
        // A volume just chosen in the player would be lost.
        let mut commands: Vec<_> = self.save_player_volume(true).into_iter().collect();
        // The engine then disconnects every server, after this wake-up.
        commands.extend(states.active_voice().map(|_| Command::LeaveVoice));
        commands
    }

    /// Whether "Quit" was asked and the engine has yet to disconnect.
    pub(crate) fn quitting(&self) -> bool {
        self.desktop.quitting == Quitting::Asked
    }

    /// The engine has disconnected every server: the interface may end.
    pub(crate) fn quit_done(&mut self) {
        self.desktop.quitting = Quitting::Done;
    }

    /// Whether the interface may end (F356).
    pub(crate) fn has_quit(&self) -> bool {
        self.desktop.quitting == Quitting::Done
    }

    /// What the icon and the badge must show: my voice state, the menu in
    /// the displayed language, and the unreads of every connected server
    /// (F351, F352, F354).
    pub(crate) fn desktop_shown(&self, states: &dyn ServerStates) -> DesktopShown {
        let mute = self.prefs.audio.mute;
        let admin = server_muted(states);
        // The entry says my own choice, inactive under an admin's (F352);
        // the image shows the microphone muted either way (F351).
        let voice = MenuVoice {
            mic_muted: !mute.transmits(),
            deafened: !mute.plays(),
            server_muted: admin,
        };
        let reaches: Vec<Reach> = self
            .slots
            .iter()
            .filter(|slot| slot.is_online())
            .filter_map(|slot| {
                let state = states.state(slot.id)?;
                Some(Reach::Online(home::server_activity(
                    state,
                    self.counting(slot.id),
                )))
            })
            .collect();
        let badge = rules::badge(home::summary(&reaches).total);
        DesktopShown {
            look: TrayLook {
                voice: TrayVoice::of(my_speech(states), voice.mic_muted || admin, voice.deafened),
                dot: badge.dot(),
            },
            menu: rules::tray_menu(self.lang(), voice, self.status_now(states)),
            badge,
        }
    }
}

/// My speech state in voice, `None` out of voice (F351): the source of my
/// own speaking indicator in the channel (F25), as the server relays it,
/// push-to-talk included. The icon changes no faster than that indicator.
fn my_speech(states: &dyn ServerStates) -> Option<SpeakingState> {
    let (server, _) = states.active_voice()?;
    let speaking = states
        .state(server)
        .is_some_and(|state| state.is_speaking(state.user_id()));
    Some(if speaking {
        SpeakingState::Speaking
    } else {
        SpeakingState::Silent
    })
}
