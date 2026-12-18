//! My status (F284 to F291): the status chosen by hand, a state of the
//! client common to all servers, "Online" at each launch and never saved
//! (F287); the last reading of the system; the status menu of my avatar.
//! The status of the moment, the one sent in `auth` and by `set_status`,
//! is decided by the rule of `presence` alone ([`effective`]).

use disvoice_protocol::Status;

use super::super::intent::{GifIntent, Intent, ProfileIntent, ReactIntent};
use super::super::states::ServerStates;
use super::AppModel;
use crate::presence::{AutoAway, AwaySettings, IdleReading, VoicePresence, effective};
use crate::servers::ConnectionStatus;

/// What the client holds of my status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Presence {
    /// Status chosen by hand (F284): "Online" at launch (F287).
    pub(crate) chosen: Status,
    /// Last reading of the system; forgotten as soon as the readings stop,
    /// so that an old reading never decides a status.
    reading: IdleReading,
    /// The status menu of my avatar is open (F284).
    pub(crate) menu: bool,
    /// The system has an idle source (F292): without one, nothing is read.
    pub(crate) supported: bool,
}

impl Default for Presence {
    fn default() -> Self {
        Self {
            chosen: Status::Online,
            reading: IdleReading::Unavailable,
            menu: false,
            supported: false,
        }
    }
}

/// The statuses, in the order of the menu.
pub(crate) const STATUSES: [Status; 4] = [
    Status::Online,
    Status::Away,
    Status::DoNotDisturb,
    Status::Invisible,
];

impl AppModel {
    /// The idle source of this system answers or not (F292), known at
    /// launch.
    pub(crate) fn set_idle_supported(&mut self, supported: bool) {
        self.presence.supported = supported;
    }

    /// Status of the moment (F287 to F290): the chosen status, or "Away"
    /// while the automatic absence is on.
    pub(crate) fn status_now(&self, states: &dyn ServerStates) -> Status {
        let voice = match states.active_voice() {
            Some(_) => VoicePresence::InVoice,
            None => VoicePresence::OutOfVoice,
        };
        let settings = AwaySettings {
            auto_away: self.interface.auto_away,
            delay: self.interface.away_delay,
        };
        effective(self.presence.chosen, self.presence.reading, voice, settings)
    }

    /// Should the system be read? Only when the rule can change something:
    /// a supported source, "Online" chosen, the setting checked, out of
    /// voice, and at least one server that is not stopped (a reconnection
    /// keeps the readings, so that its `auth` carries "Away", F287). When
    /// not, the last reading is forgotten.
    pub(crate) fn follow_idle(&mut self, states: &dyn ServerStates) -> bool {
        let wanted = self.presence.supported
            && self.presence.chosen == Status::Online
            && self.interface.auto_away == AutoAway::On
            && states.active_voice().is_none()
            && self
                .slots
                .iter()
                .any(|slot| !matches!(slot.status, ConnectionStatus::Stopped(_)));
        if !wanted {
            self.presence.reading = IdleReading::Unavailable;
        }
        wanted
    }

    /// A reading of the system, kept only while readings are wanted.
    pub(crate) fn idle_read(&mut self, reading: IdleReading, states: &dyn ServerStates) {
        if self.follow_idle(states) {
            self.presence.reading = reading;
        }
    }

    /// Status chosen by hand, for all servers (F284); the menu closes.
    pub(super) fn choose_status(&mut self, status: Status) {
        self.presence.chosen = status;
        self.presence.menu = false;
    }

    /// Before any action: the open status menu closes, except for its own
    /// actions and what is not a gesture of the user (system, thread
    /// position, pointer over a reaction, GIFs near the visible zone).
    /// Escape that closes it does nothing else. `true` if the action is
    /// used up.
    pub(super) fn status_menu_takes(&mut self, intent: &Intent) -> bool {
        let own = matches!(
            intent,
            Intent::Profile(ProfileIntent::ToggleStatusMenu | ProfileIntent::ChooseStatus(_))
                | Intent::PlaceViewerWindow(_)
                | Intent::SystemAppearance(_)
                | Intent::ThreadScrolled(_)
                | Intent::React(ReactIntent::Pointer(..))
                | Intent::Gifs(GifIntent::Near(_))
        );
        if own || !self.presence.menu {
            return false;
        }
        self.presence.menu = false;
        *intent == Intent::Cancel
    }
}
