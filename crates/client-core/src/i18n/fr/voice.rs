//! Vocal, en français.

use crate::app::VoiceLinkView;
use crate::audio::MuteState;
use crate::i18n::voice::{VoiceLabel, VoiceText};

pub(crate) fn label(label: VoiceLabel) -> &'static str {
    match label {
        VoiceLabel::UnnamedChannel => "canal vocal",
        VoiceLabel::Link(VoiceLinkView::Connecting) => "Connexion au vocal…",
        VoiceLabel::Link(VoiceLinkView::Connected) => "Vocal connecté",
        VoiceLabel::Link(VoiceLinkView::Reconnecting) => "Reconnexion au vocal…",
        VoiceLabel::Link(VoiceLinkView::Unreachable) => {
            "Audio injoignable : vérifiez l'adresse audio du serveur"
        }
        VoiceLabel::MicHint(MuteState::Open) => "Couper le micro",
        VoiceLabel::MicHint(MuteState::MicMuted) => "Rouvrir le micro",
        VoiceLabel::MicHint(MuteState::Deafened) => "Rouvrir le micro et le casque",
        VoiceLabel::DeafenHint(MuteState::Open | MuteState::MicMuted) => "Couper le casque",
        VoiceLabel::DeafenHint(MuteState::Deafened) => "Rouvrir le casque",
        VoiceLabel::MicMutedByAdmin => "Micro coupé par un admin",
        VoiceLabel::ServerUnmute => "Rétablir son micro",
        VoiceLabel::ServerMute => "Couper son micro",
        VoiceLabel::RemoveFromVoice => "Sortir du vocal",
        VoiceLabel::ModerationTitle => "MODÉRATION VOCALE",
        VoiceLabel::UserCard => "Fiche de cet utilisateur",
        VoiceLabel::Leave => "Quitter",
        VoiceLabel::VoiceVolume => "Volume des voix",
        VoiceLabel::BackToCall => "Revenir à l'appel",
    }
}

pub(crate) fn text(text: &VoiceText) -> String {
    match text {
        VoiceText::Place { channel, server } => format!("{channel} / {server}"),
        VoiceText::Me(name) => format!("{name} (vous)"),
        VoiceText::MoveTo(channel) => format!("Déplacer vers « {channel} »"),
        VoiceText::Refused(reason) => format!("Canal vocal refusé : {reason}"),
        VoiceText::JoinFailed(reason) => format!("Vocal impossible : {reason}"),
        VoiceText::AudioFailed(reason) => format!("Audio indisponible : {reason}"),
    }
}
