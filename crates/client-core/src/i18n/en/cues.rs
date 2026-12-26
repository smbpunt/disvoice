//! Interface sounds, in English.

use crate::audio::{CueCategory, CueKind};
use crate::i18n::cues::CueLabel;

pub(crate) fn label(label: CueLabel) -> &'static str {
    match label {
        CueLabel::Category(category) => category_label(category),
        CueLabel::Cue(kind) => cue_label(kind),
        CueLabel::Listen => "Listen",
    }
}

fn category_label(category: CueCategory) -> &'static str {
    match category {
        CueCategory::VoiceMoves => "Voice arrivals and departures",
        CueCategory::MicAndHeadset => "Mic and headphones",
        CueCategory::Messages => "Messages and mentions",
        CueCategory::AdminActions => "Admin actions",
        CueCategory::ScreenShare => "Share, webcam and video",
    }
}

fn cue_label(kind: CueKind) -> &'static str {
    match kind {
        CueKind::Joined => "Arrival",
        CueKind::Left => "Departure",
        CueKind::MovedIn => "Moved into my channel",
        CueKind::MovedOut => "Moved out of my channel",
        CueKind::MicMuted => "Mic muted",
        CueKind::MicUnmuted => "Mic unmuted",
        CueKind::Deafened => "Headphones muted",
        CueKind::Undeafened => "Headphones unmuted",
        CueKind::Unheard => "Nobody can hear you",
        CueKind::Mention => "Mention",
        CueKind::DirectMessage => "Direct message",
        CueKind::Message => "Message",
        CueKind::AdminMuted => "Mic muted by an admin",
        CueKind::AdminUnmuted => "Mic unmuted by an admin",
        CueKind::Removed => "Removed from voice",
        CueKind::Kicked => "Kicked",
        CueKind::Banned => "Banned",
        CueKind::Promoted => "Made admin",
        CueKind::Demoted => "Admin role removed",
        CueKind::ProfileModerated => "Profile changed by an admin",
        CueKind::ShareStarted => "Share started",
        CueKind::ShareStoppedByAdmin => "Share stopped by an admin",
        CueKind::WebcamStarted => "Webcam turned on",
        CueKind::VideoLaunched => "Video launched",
    }
}
