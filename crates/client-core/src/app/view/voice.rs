//! Vocal à l'écran : canal actif tous serveurs confondus (F07), état de la
//! liaison, boutons micro et casque en icônes (F21, F139), participants et
//! qui parle (F25), leur état micro/casque et la coupure par un admin
//! (F109, F140).

use disvoice_protocol::{ChannelId, SelfVoice, UserId};

use super::super::model::{AppModel, server_muted};
use super::super::states::ServerStates;
use super::{
    ControlsView, IconTone, ParticipantIcon, ParticipantView, VoiceBarView, VoiceIcon,
    VoiceLinkView,
};
use crate::audio::MuteState;
use crate::servers::{ConnectionStatus, VoiceStatus};
use crate::state::ServerState;

/// Canal vocal actif et état de sa liaison.
pub(super) fn bar(model: &AppModel, states: &dyn ServerStates) -> Option<VoiceBarView> {
    let (server, channel) = states.active_voice()?;
    let slot = model.slot(server)?;
    let state = states.state(server);
    let channel_name = state
        .and_then(|state| state.channels().iter().find(|c| c.id == channel))
        .map_or_else(|| "canal vocal".to_owned(), |c| c.name.to_string());
    let server_name = super::sidebar::name(slot, state);
    let reconnecting = matches!(slot.status, ConnectionStatus::Reconnecting { .. });
    let link = if reconnecting {
        VoiceLinkView::Reconnecting
    } else {
        link(model.voice_links.get(&server), channel)
    };
    let status = match link {
        VoiceLinkView::Connecting => "Connexion au vocal…",
        VoiceLinkView::Connected => "Vocal connecté",
        VoiceLinkView::Reconnecting => "Reconnexion au vocal…",
        VoiceLinkView::Unreachable => "Audio injoignable : vérifiez l'adresse audio du serveur",
    };
    Some(VoiceBarView {
        server,
        channel,
        place: format!("{channel_name} / {server_name}"),
        link,
        status: status.to_owned(),
    })
}

fn link(status: Option<&VoiceStatus>, channel: ChannelId) -> VoiceLinkView {
    match status {
        Some(VoiceStatus::Connected(current)) if *current == channel => VoiceLinkView::Connected,
        Some(VoiceStatus::Interrupted(_)) => VoiceLinkView::Reconnecting,
        Some(VoiceStatus::Unreachable(_)) => VoiceLinkView::Unreachable,
        Some(
            VoiceStatus::Joining(_)
            | VoiceStatus::Connected(_)
            | VoiceStatus::Left
            | VoiceStatus::Refused(..),
        )
        | None => VoiceLinkView::Connecting,
    }
}

/// Boutons micro et casque (F21, F139) ; tant qu'un admin a coupé le
/// micro dans le vocal actif, le bouton micro est inactif et le dit (F109).
pub(super) fn controls(model: &AppModel, states: &dyn ServerStates) -> ControlsView {
    let mute = model.prefs.audio.mute;
    let server_muted = server_muted(states);
    let (mic_hint, deafen_hint) = match mute {
        MuteState::Open => ("Couper le micro", "Couper le casque"),
        MuteState::MicMuted => ("Rouvrir le micro", "Couper le casque"),
        MuteState::Deafened => ("Rouvrir le micro et le casque", "Rouvrir le casque"),
    };
    let mic_hint = if server_muted {
        "Micro coupé par un admin"
    } else {
        mic_hint
    };
    let (mic_icon, deafen_icon) = control_icons(mute, server_muted);
    ControlsView {
        mic_muted: !mute.transmits() || server_muted,
        server_muted,
        deafened: !mute.plays(),
        mic_hint: mic_hint.to_owned(),
        deafen_hint: deafen_hint.to_owned(),
        mic_icon,
        deafen_icon,
    }
}

/// Icônes de mes boutons micro et casque (F139) : le micro est barré dès
/// qu'il est coupé, par moi, par le casque ou par un admin.
pub(super) fn control_icons(mute: MuteState, server_muted: bool) -> (VoiceIcon, VoiceIcon) {
    let mic = if mute.transmits() && !server_muted {
        VoiceIcon::Mic
    } else {
        VoiceIcon::MicOff
    };
    let deafen = if mute.plays() {
        VoiceIcon::Headphones
    } else {
        VoiceIcon::HeadphoneOff
    };
    (mic, deafen)
}

/// Icônes à droite du nom d'un participant (F140) : casque barré gris s'il
/// a coupé son casque, sinon micro barré gris s'il a coupé son micro ;
/// micro barré rouge s'il est coupé par un admin, qui remplace le micro
/// gris et s'ajoute au casque gris. État inconnu : rien de choisi par lui.
pub(super) fn participant_icons(
    self_voice: Option<SelfVoice>,
    server_muted: bool,
) -> Vec<ParticipantIcon> {
    let muted = |icon| ParticipantIcon {
        icon,
        tone: IconTone::Muted,
    };
    let own = match self_voice {
        Some(SelfVoice::Deafened) => Some(muted(VoiceIcon::HeadphoneOff)),
        Some(SelfVoice::Muted) if !server_muted => Some(muted(VoiceIcon::MicOff)),
        Some(SelfVoice::Muted | SelfVoice::Open) | None => None,
    };
    let admin = server_muted.then_some(ParticipantIcon {
        icon: VoiceIcon::MicOff,
        tone: IconTone::Danger,
    });
    own.into_iter().chain(admin).collect()
}

/// Participants d'un canal vocal (F12), qui parle (F25) et leur état
/// micro/casque (F140). Le volume local (F24) n'est plus affiché à côté du
/// nom (F141) : il se règle dans la fiche.
pub(super) fn participants(state: &ServerState, channel: ChannelId) -> Vec<ParticipantView> {
    state
        .voice_participants(channel)
        .into_iter()
        .map(|user| {
            let name = nickname(state, user);
            let me = user == state.user_id();
            let server_muted = state.is_server_muted(user);
            ParticipantView {
                user,
                label: if me {
                    format!("{name} (vous)")
                } else {
                    name.clone()
                },
                name,
                speaking: state.is_speaking(user),
                server_muted,
                me,
                icons: participant_icons(state.self_voice(user), server_muted),
            }
        })
        .collect()
}

/// Pseudo d'un utilisateur en ligne, sinon son identifiant.
pub(crate) fn nickname(state: &ServerState, user: UserId) -> String {
    state
        .users()
        .iter()
        .find(|online| online.user_id == user)
        .map_or_else(|| format!("#{user}"), |online| online.nickname.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIC_GRAY: ParticipantIcon = ParticipantIcon {
        icon: VoiceIcon::MicOff,
        tone: IconTone::Muted,
    };
    const HEADPHONE_GRAY: ParticipantIcon = ParticipantIcon {
        icon: VoiceIcon::HeadphoneOff,
        tone: IconTone::Muted,
    };
    const MIC_RED: ParticipantIcon = ParticipantIcon {
        icon: VoiceIcon::MicOff,
        tone: IconTone::Danger,
    };

    /// F140 : aucune, micro gris, casque gris, micro rouge, casque gris et
    /// micro rouge ; le micro rouge remplace le micro gris.
    #[test]
    fn participant_icons_for_every_combination() {
        let cases = [
            (None, false, vec![]),
            (Some(SelfVoice::Open), false, vec![]),
            (Some(SelfVoice::Muted), false, vec![MIC_GRAY]),
            (Some(SelfVoice::Deafened), false, vec![HEADPHONE_GRAY]),
            (None, true, vec![MIC_RED]),
            (Some(SelfVoice::Open), true, vec![MIC_RED]),
            (Some(SelfVoice::Muted), true, vec![MIC_RED]),
            (
                Some(SelfVoice::Deafened),
                true,
                vec![HEADPHONE_GRAY, MIC_RED],
            ),
        ];
        for (self_voice, server_muted, expected) in cases {
            assert_eq!(
                participant_icons(self_voice, server_muted),
                expected,
                "{self_voice:?}, coupé par un admin : {server_muted}"
            );
        }
    }

    /// F139 : micro barré s'il est coupé par moi, par le casque ou par un
    /// admin ; casque barré s'il est coupé.
    #[test]
    fn control_icons_for_every_combination() {
        use VoiceIcon::{HeadphoneOff, Headphones, Mic, MicOff};
        let cases = [
            (MuteState::Open, false, (Mic, Headphones)),
            (MuteState::MicMuted, false, (MicOff, Headphones)),
            (MuteState::Deafened, false, (MicOff, HeadphoneOff)),
            (MuteState::Open, true, (MicOff, Headphones)),
            (MuteState::MicMuted, true, (MicOff, Headphones)),
            (MuteState::Deafened, true, (MicOff, HeadphoneOff)),
        ];
        for (mute, server_muted, expected) in cases {
            assert_eq!(control_icons(mute, server_muted), expected, "{mute:?}");
        }
    }
}
