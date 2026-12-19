//! The launch at session start in the model (F355, A4): the box shows the
//! system's registration, read when its tab opens and when the window
//! comes back; a click changes it at once and the reading that follows
//! gives the system's word. A refusal is said next to the box.

use super::super::command::{Command, DesktopCommand};
use super::AppModel;
use crate::desktop::AutostartError;

/// What the engine brings back from the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AutostartOutcome {
    /// The registration, as the system says after the order.
    pub(crate) reading: Result<bool, AutostartError>,
    /// The change asked for was refused.
    pub(crate) refused: Option<AutostartError>,
}

impl AppModel {
    /// Reads the registration again, where the system has one.
    pub(crate) fn read_autostart(&self) -> Vec<Command> {
        if self.desktop.autostart_available {
            vec![Command::Desktop(DesktopCommand::ReadAutostart)]
        } else {
            Vec::new()
        }
    }

    /// The box shows the change at once; the reading that follows the
    /// change gives the system's word (A4).
    pub(super) fn toggle_autostart(&mut self) -> Vec<Command> {
        let Some(on) = self
            .desktop
            .autostart
            .filter(|_| self.desktop.autostart_available)
        else {
            return Vec::new();
        };
        self.desktop.autostart = Some(!on);
        vec![Command::Desktop(DesktopCommand::SetAutostart(!on))]
    }

    /// "Start minimized" is active only with the launch at session start
    /// checked and the icon on this system (F355).
    pub(crate) fn start_minimized_allowed(&self) -> bool {
        self.desktop.tray && self.desktop.autostart == Some(true)
    }

    /// What the system says of the registration (F355): the box follows
    /// the reading, a failed reading keeps the last one; the refusal, or the
    /// failed reading, is kept for the note next to the box.
    pub(crate) fn autostart_done(&mut self, outcome: AutostartOutcome) {
        let AutostartOutcome { reading, refused } = outcome;
        let failed = match reading {
            Ok(on) => {
                self.desktop.autostart = Some(on);
                refused
            }
            Err(error) => Some(refused.unwrap_or(error)),
        };
        if let Some(error) = &failed {
            tracing::warn!("{error}");
        }
        self.desktop.autostart_failed = failed;
    }
}
