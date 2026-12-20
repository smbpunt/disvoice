//! Icon near the clock (F351, F352): menu bar on macOS, notification
//! area on Windows. Its image says my voice state, its menu repeats the
//! client's buttons, and a click on it brings the window back.

use disvoice_protocol::{SpeakingState, Status};

/// Image of the icon, from my voice state (F351).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrayVoice {
    /// Not in a voice channel, microphone and sound open.
    OutOfVoice,
    /// In a voice channel, microphone and sound open, silent.
    InVoice,
    /// In a voice channel, my voice detected and sent, as my own speaking
    /// indicator in the channel shows it.
    Speaking,
    /// Microphone muted, by me or by an admin.
    MicMuted,
    /// Sound muted (the microphone with it).
    SoundMuted,
}

impl TrayVoice {
    /// The image of my voice state: a muted sound wins over a muted
    /// microphone, which wins over speaking, then over being in voice; a
    /// microphone muted by an admin shows as muted (F351). `voice` is
    /// `None` out of voice, my speech state in voice. The mute state is
    /// kept out of voice (F21): it shows there too.
    pub fn of(voice: Option<SpeakingState>, mic_muted: bool, deafened: bool) -> Self {
        if deafened {
            Self::SoundMuted
        } else if mic_muted {
            Self::MicMuted
        } else {
            match voice {
                Some(SpeakingState::Speaking) => Self::Speaking,
                Some(SpeakingState::Silent) => Self::InVoice,
                None => Self::OutOfVoice,
            }
        }
    }
}

/// What the icon shows: the image of my voice state, and a dot when
/// something is unread (F354), where the system allows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TrayLook {
    /// Image of my voice state.
    pub voice: TrayVoice,
    /// Unread messages or mentions somewhere.
    pub dot: bool,
}

/// What a click on the icon or an entry of its menu asks for (F352).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrayAction {
    /// Click on the icon, or "Open Disvoice": the window comes back (F353).
    Open,
    /// "Mute the microphone" or "Unmute the microphone".
    ToggleMic,
    /// "Mute the sound" or "Unmute the sound".
    ToggleDeafen,
    /// One of the four statuses.
    Status(Status),
    /// "Quit": the client really ends (F356).
    Quit,
}

/// Entry of the icon's menu, already worded in the client's language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayEntry {
    /// Text of the entry.
    pub label: String,
    /// What choosing it does.
    pub action: TrayAction,
    /// Shown with a check mark (my status).
    pub checked: bool,
    /// Can be chosen ("Mute the microphone" cannot while an admin muted
    /// it).
    pub enabled: bool,
}

/// The icon's menu: groups of entries, a separator between two groups.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrayMenu {
    /// The groups, top to bottom.
    pub groups: Vec<Vec<TrayEntry>>,
}

impl TrayMenu {
    /// The entries, top to bottom, without the separators.
    pub fn entries(&self) -> impl Iterator<Item = &TrayEntry> {
        self.groups.iter().flatten()
    }
}

/// What the icon tells the client, on the system's own thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrayEvent {
    /// A click on the icon or an entry of its menu.
    Action(TrayAction),
    /// The icon is in place, or can no longer be (Windows: the notification
    /// area is not ready at session start, or Explorer restarted). Without
    /// it, the close button quits (F350).
    Available(bool),
}

/// Where the system sends what the icon tells: called on the system's own
/// thread, it must only pass the event on.
pub type TrayEvents = Box<dyn Fn(TrayEvent) + Send + Sync>;

/// The icon near the clock of this system, present as long as the client
/// runs (F351). Its events go to the [`TrayEvents`] given when it was
/// made. No call waits on the system: an implementation that must run on
/// another thread queues the order there.
pub trait TrayIcon: Send {
    /// Whether this system has an icon near the clock, as known when the
    /// client starts; a change comes later as [`TrayEvent::Available`].
    /// Without it, the close button quits (F350) and the client never
    /// starts hidden (F355).
    fn available(&self) -> bool;

    /// Shows this image; called when it changes.
    fn show(&mut self, look: TrayLook);

    /// Replaces the menu; called when it changes.
    fn set_menu(&mut self, menu: &TrayMenu);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F351: the sound muted wins, then the microphone muted (by me or by an
    /// admin, both give `mic_muted`), then speaking, then being in voice.
    #[test]
    fn the_image_follows_the_voice_state() {
        const OUT: Option<SpeakingState> = None;
        const SILENT: Option<SpeakingState> = Some(SpeakingState::Silent);
        const SPEAKING: Option<SpeakingState> = Some(SpeakingState::Speaking);
        let cases = [
            ((OUT, false, false), TrayVoice::OutOfVoice),
            ((SILENT, false, false), TrayVoice::InVoice),
            ((SPEAKING, false, false), TrayVoice::Speaking),
            ((SILENT, true, false), TrayVoice::MicMuted),
            ((SPEAKING, true, false), TrayVoice::MicMuted),
            ((OUT, true, false), TrayVoice::MicMuted),
            ((SILENT, true, true), TrayVoice::SoundMuted),
            ((SPEAKING, true, true), TrayVoice::SoundMuted),
            ((SPEAKING, false, true), TrayVoice::SoundMuted),
            ((OUT, true, true), TrayVoice::SoundMuted),
            ((SILENT, false, true), TrayVoice::SoundMuted),
        ];
        for ((voice, mic, deafened), image) in cases {
            assert_eq!(
                TrayVoice::of(voice, mic, deafened),
                image,
                "{voice:?} {mic} {deafened}"
            );
        }
    }
}
