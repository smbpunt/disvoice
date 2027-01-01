//! Voice, in French.

use crate::app::{CallStatus, VoiceLinkView};
use crate::audio::MuteState;
use crate::i18n::voice::{VoiceLabel, VoiceText};
use crate::state::MicLock;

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
        VoiceLabel::MicLocked(MicLock::Admin) => "Micro coupé par un modérateur",
        VoiceLabel::MicLocked(MicLock::ListenOnly) => {
            "Vous n'avez pas le droit de parler dans ce canal"
        }
        VoiceLabel::Unheard => "On ne vous entend pas",
        VoiceLabel::ServerUnmute => "Rétablir son micro",
        VoiceLabel::ServerMute => "Couper son micro",
        VoiceLabel::RemoveFromVoice => "Sortir du vocal",
        VoiceLabel::ModerationTitle => "MODÉRATION VOCALE",
        VoiceLabel::UserCard => "Fiche de cet utilisateur",
        VoiceLabel::Leave => "Quitter",
        VoiceLabel::VoiceVolume => "Volume des voix",
        VoiceLabel::BackToCall => "Revenir à l'appel",
        VoiceLabel::Status(CallStatus::AdminMuted) => "Coupé par un modérateur",
        VoiceLabel::Status(CallStatus::ListenOnly) => "Écoute seulement",
        VoiceLabel::Status(CallStatus::Deafened) => "Casque coupé",
        VoiceLabel::Status(CallStatus::Muted) => "Micro coupé",
        VoiceLabel::Status(CallStatus::Sharing) => "Partage son écran",
        VoiceLabel::Status(CallStatus::Speaking) => "Parle",
        VoiceLabel::Status(CallStatus::You) => "Vous",
        VoiceLabel::Status(CallStatus::Listening) => "Écoute",
        VoiceLabel::OpenChat => "Ouvrir le chat du salon",
    }
}

pub(crate) fn text(text: &VoiceText) -> String {
    match text {
        VoiceText::Place { channel, server } => format!("{channel} / {server}"),
        VoiceText::OnlineTitle(count) => format!("En ligne · {count}"),
        VoiceText::InVoice(channel) => format!("En vocal · {channel}"),
        VoiceText::Me(name) => format!("{name} (vous)"),
        VoiceText::MoveTo(channel) => format!("Déplacer vers « {channel} »"),
        VoiceText::Refused(reason) => format!("Canal vocal refusé : {reason}"),
        VoiceText::JoinFailed(reason) => format!("Vocal impossible : {reason}"),
        VoiceText::AudioFailed(reason) => format!("Audio indisponible : {reason}"),
    }
}
