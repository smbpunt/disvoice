//! Voice: active channel bar, microphone and headset buttons, participants
//! and voice moderation (F07, F12, F21, F108 to F111, F139, F445), call bar
//! (F166, F182), call view and online members (F181, F183).

use super::{Lang, en, fr};
use crate::app::{CallStatus, VoiceLinkView};
use crate::audio::MuteState;
use crate::state::MicLock;

/// Short label of the voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceLabel {
    /// Voice channel whose name is not known yet.
    UnnamedChannel,
    /// State of the voice link.
    Link(VoiceLinkView),
    /// Tooltip of the microphone button, by state.
    MicHint(MuteState),
    /// Tooltip of the headset button, by state.
    DeafenHint(MuteState),
    /// Tooltip of the inactive microphone button: why (F109, F605).
    MicLocked(MicLock),
    /// Next to the blinking microphone button: I speak and nobody hears me
    /// (F445).
    Unheard,
    /// Moderation: restore the microphone (F108).
    ServerUnmute,
    /// Moderation: mute the microphone.
    ServerMute,
    /// Moderation: remove from voice (F111).
    RemoveFromVoice,
    /// Title of the voice moderation menu, in capitals (F108).
    ModerationTitle,
    /// Tooltip of a participant, which opens their card (F24).
    UserCard,
    /// Button of the call bar that leaves voice (F182).
    Leave,
    /// Voices volume slider of the call bar (F182).
    VoiceVolume,
    /// Tooltip of the channel named by the call bar, which leads back to
    /// the call view (F166).
    BackToCall,
    /// State under the name of a participant of the call view (F181).
    Status(CallStatus),
    /// Tooltip of the call view button that opens the channel's chat (F184).
    OpenChat,
}

impl VoiceLabel {
    /// Why this member cannot speak, on their card.
    pub(crate) fn of_member(lock: MicLock) -> Self {
        match lock {
            MicLock::Admin => Self::MicLocked(lock),
            MicLock::ListenOnly => Self::Status(CallStatus::ListenOnly),
        }
    }

    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::voice::label(self),
            Lang::En => en::voice::label(self),
        }
    }
}

/// Sentence of the voice, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceText {
    /// Channel and server of the active voice.
    Place {
        /// Channel name.
        channel: String,
        /// Server name.
        server: String,
    },
    /// My name in the list of participants.
    Me(String),
    /// Title of the online members column, with their number (F183).
    OnlineTitle(usize),
    /// Voice channel where a member is, or me (F180, F183).
    InVoice(String),
    /// Moderation: move to this channel (F110).
    MoveTo(String),
    /// Voice channel refused by the server, with the reason.
    Refused(String),
    /// The manager refuses to join, with the reason.
    JoinFailed(String),
    /// Audio chain failed, with the reason.
    AudioFailed(String),
}

impl VoiceText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::voice::text(self),
            Lang::En => en::voice::text(self),
        }
    }
}
