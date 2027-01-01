//! Microphone and headset icons on screen: my buttons (F139) and the state
//! of each participant (F140), who speaks and who has the priority (F25, F439).

use crate::state::MicLock;

/// Lucide icon set icon for the microphone and the headset (F139, F140).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceIcon {
    /// Micro ouvert (`mic`).
    Mic,
    /// Crossed-out microphone (`mic-off`).
    MicOff,
    /// Casque ouvert (`headphones`).
    Headphones,
    /// Crossed-out headset (`headphone-off`).
    HeadphoneOff,
    /// Priority speaker (`megaphone`, F439).
    Megaphone,
}

/// Does a participant speak (F25)? The ring around their avatar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpeakingView {
    /// No ring.
    #[default]
    Silent,
    /// Ring of who speaks.
    Speaking,
    /// Priority speaker of my channel (F439): a ring of their own, kept
    /// even through a silence.
    Priority,
}

impl SpeakingView {
    /// Shown as speaking, with priority or not.
    pub fn is_speaking(self) -> bool {
        match self {
            SpeakingView::Speaking | SpeakingView::Priority => true,
            SpeakingView::Silent => false,
        }
    }
}

/// Color of a participant's state icon (F140).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconTone {
    /// Coral: microphone or headset cut by the user themselves (R5 of the
    /// V1.4 trials, like the `Appel` mockup).
    SelfMuted,
    /// Alert: cut by an admin.
    Alert,
    /// Muted: may only listen (F605).
    Muted,
    /// Accent: priority speaker (F439), whose ring has its own color.
    Accent,
}

impl MicLock {
    /// Color of the crossed-out microphone: red for the cut by an admin.
    pub(super) fn tone(self) -> IconTone {
        match self {
            Self::Admin => IconTone::Alert,
            Self::ListenOnly => IconTone::Muted,
        }
    }
}

/// Icon displayed to the right of a participant's name (F140).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParticipantIcon {
    /// Dessin.
    pub icon: VoiceIcon,
    /// Couleur.
    pub tone: IconTone,
}

/// State displayed under a participant's name in the call view (F181):
/// one only, the first true in the order of the variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallStatus {
    /// "Cut by an admin" (F108, F109).
    AdminMuted,
    /// "Listening only", without the right to speak (F605).
    ListenOnly,
    /// "Headset muted".
    Deafened,
    /// "Microphone muted".
    Muted,
    /// "Shares their screen" (F117).
    Sharing,
    /// « Parle » (F25).
    Speaking,
    /// « Vous ».
    You,
    /// "Listening".
    Listening,
}

/// Color of the state under a name in the call view (F181).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    /// Accent: they are speaking.
    Accent,
    /// Alert: cut by an admin.
    Alert,
    /// Muted: everything else.
    Muted,
}

impl CallStatus {
    /// Color of this state: the accent for speech, the
    /// alert for the cut by an admin, like its pictogram (F140).
    pub fn tone(self) -> StatusTone {
        match self {
            CallStatus::Speaking => StatusTone::Accent,
            CallStatus::AdminMuted => StatusTone::Alert,
            CallStatus::ListenOnly
            | CallStatus::Deafened
            | CallStatus::Muted
            | CallStatus::Sharing
            | CallStatus::You
            | CallStatus::Listening => StatusTone::Muted,
        }
    }
}
