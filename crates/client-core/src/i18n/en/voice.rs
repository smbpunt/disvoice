//! Voice, in English.

use crate::app::{CallStatus, VoiceLinkView};
use crate::audio::MuteState;
use crate::i18n::voice::{VoiceLabel, VoiceText};
use crate::state::MicLock;

pub(crate) fn label(label: VoiceLabel) -> &'static str {
    match label {
        VoiceLabel::UnnamedChannel => "voice channel",
        VoiceLabel::Link(VoiceLinkView::Connecting) => "Connecting to voice…",
        VoiceLabel::Link(VoiceLinkView::Connected) => "Voice connected",
        VoiceLabel::Link(VoiceLinkView::Reconnecting) => "Reconnecting to voice…",
        VoiceLabel::Link(VoiceLinkView::Unreachable) => {
            "Audio unreachable: check the server's audio address"
        }
        VoiceLabel::MicHint(MuteState::Open) => "Mute mic",
        VoiceLabel::MicHint(MuteState::MicMuted) => "Unmute mic",
        VoiceLabel::MicHint(MuteState::Deafened) => "Unmute mic and headphones",
        VoiceLabel::DeafenHint(MuteState::Open | MuteState::MicMuted) => "Mute headphones",
        VoiceLabel::DeafenHint(MuteState::Deafened) => "Unmute headphones",
        VoiceLabel::MicLocked(MicLock::Admin) => "Mic muted by a moderator",
        VoiceLabel::MicLocked(MicLock::ListenOnly) => {
            "You are not allowed to speak in this channel"
        }
        VoiceLabel::Unheard => "Nobody can hear you",
        VoiceLabel::ServerUnmute => "Unmute their mic",
        VoiceLabel::ServerMute => "Mute their mic",
        VoiceLabel::RemoveFromVoice => "Remove from voice",
        VoiceLabel::ModerationTitle => "VOICE MODERATION",
        VoiceLabel::UserCard => "User profile",
        VoiceLabel::Leave => "Leave",
        VoiceLabel::VoiceVolume => "Voice volume",
        VoiceLabel::BackToCall => "Back to the call",
        VoiceLabel::Status(CallStatus::AdminMuted) => "Muted by a moderator",
        VoiceLabel::Status(CallStatus::ListenOnly) => "Listening only",
        VoiceLabel::Status(CallStatus::Deafened) => "Headphones muted",
        VoiceLabel::Status(CallStatus::Muted) => "Mic muted",
        VoiceLabel::Status(CallStatus::Sharing) => "Sharing their screen",
        VoiceLabel::Status(CallStatus::Speaking) => "Speaking",
        VoiceLabel::Status(CallStatus::You) => "You",
        VoiceLabel::Status(CallStatus::Listening) => "Listening",
        VoiceLabel::OpenChat => "Open the channel chat",
    }
}

pub(crate) fn text(text: &VoiceText) -> String {
    match text {
        VoiceText::Place { channel, server } => format!("{channel} / {server}"),
        VoiceText::OnlineTitle(count) => format!("Online · {count}"),
        VoiceText::InVoice(channel) => format!("In voice · {channel}"),
        VoiceText::Me(name) => format!("{name} (you)"),
        VoiceText::MoveTo(channel) => format!("Move to “{channel}”"),
        VoiceText::Refused(reason) => format!("Voice channel refused: {reason}"),
        VoiceText::JoinFailed(reason) => format!("Cannot join voice: {reason}"),
        VoiceText::AudioFailed(reason) => format!("Audio unavailable: {reason}"),
    }
}
