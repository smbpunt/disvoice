//! Vocal, en anglais.

use crate::app::VoiceLinkView;
use crate::audio::MuteState;
use crate::i18n::voice::{VoiceLabel, VoiceText};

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
        VoiceLabel::MicMutedByAdmin => "Mic muted by an admin",
        VoiceLabel::ServerUnmute => "Unmute their mic",
        VoiceLabel::ServerMute => "Mute their mic",
        VoiceLabel::RemoveFromVoice => "Remove from voice",
        VoiceLabel::ModerationTitle => "VOICE MODERATION",
        VoiceLabel::UserCard => "User profile",
        VoiceLabel::Leave => "Leave",
        VoiceLabel::VoiceVolume => "Voice volume",
        VoiceLabel::BackToCall => "Back to the call",
    }
}

pub(crate) fn text(text: &VoiceText) -> String {
    match text {
        VoiceText::Place { channel, server } => format!("{channel} / {server}"),
        VoiceText::Me(name) => format!("{name} (you)"),
        VoiceText::MoveTo(channel) => format!("Move to “{channel}”"),
        VoiceText::Refused(reason) => format!("Voice channel refused: {reason}"),
        VoiceText::JoinFailed(reason) => format!("Cannot join voice: {reason}"),
        VoiceText::AudioFailed(reason) => format!("Audio unavailable: {reason}"),
    }
}
