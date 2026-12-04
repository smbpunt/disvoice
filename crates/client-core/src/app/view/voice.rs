//! Vocal à l'écran : canal actif tous serveurs confondus (F07), état de la
//! liaison, boutons micro et casque (F21), participants et qui parle (F25),
//! micro coupé par un admin (F109).

use disvoice_protocol::{ChannelId, UserId};

use super::super::model::{AppModel, server_muted};
use super::super::states::ServerStates;
use super::{ControlsView, ParticipantView, VoiceBarView, VoiceLinkView};
use crate::audio::MuteState;
use crate::servers::{ConnectionStatus, ServerId, VoiceStatus};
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

/// Boutons micro et casque (F21) ; tant qu'un admin a coupé le micro dans
/// le vocal actif, le bouton micro est inactif et le dit (F109).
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
    ControlsView {
        mic_muted: !mute.transmits() || server_muted,
        server_muted,
        deafened: !mute.plays(),
        mic_hint: mic_hint.to_owned(),
        deafen_hint: deafen_hint.to_owned(),
    }
}

/// Participants d'un canal vocal (F12), qui parle (F25) et volume local
/// (F24).
pub(super) fn participants(
    model: &AppModel,
    server: ServerId,
    state: &ServerState,
    channel: ChannelId,
) -> Vec<ParticipantView> {
    let address = model.slot(server).map(|slot| &slot.saved.address);
    state
        .voice_participants(channel)
        .into_iter()
        .map(|user| {
            let name = nickname(state, user);
            let me = user == state.user_id();
            let volume = address
                .map(|address| model.prefs.volume(address, user).percent())
                .filter(|percent| *percent != 100)
                .map(|percent| format!("{percent} %"));
            let label = match (&volume, me) {
                (_, true) => format!("{name} (vous)"),
                (Some(volume), false) => format!("{name} · {volume}"),
                (None, false) => name.clone(),
            };
            ParticipantView {
                user,
                name,
                speaking: state.is_speaking(user),
                server_muted: state.is_server_muted(user),
                me,
                volume,
                label,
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
