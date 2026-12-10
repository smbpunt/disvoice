//! Liste des canaux par catégories (F10, F11, F180), avec les participants
//! des canaux vocaux et leur nombre (F12, F180), les non-lus par canal
//! (F35) et, à part, ceux qui me mentionnent (F115).

use disvoice_protocol::{ChannelId, ChannelInfo, ChannelKind};

use super::super::home;
use super::super::intent::Intent;
use super::super::model::{AppModel, Slot};
use super::{ChannelGroup, ChannelItem, ChannelKindView, badge, share, voice};
use crate::state::ServerState;

/// Canaux hors catégorie d'abord, puis chaque catégorie dans l'ordre,
/// même vide : les catégories du serveur sont gardées (F180).
pub(super) fn groups(
    model: &AppModel,
    slot: &Slot,
    state: &ServerState,
    active_voice: Option<ChannelId>,
) -> Vec<ChannelGroup> {
    let line = |channel: &ChannelInfo| item(model, slot, state, channel, active_voice);
    let loose: Vec<ChannelItem> = state
        .channels()
        .iter()
        .filter(|channel| channel.category_id.is_none())
        .map(line)
        .collect();
    let mut groups = Vec::new();
    if !loose.is_empty() {
        groups.push(ChannelGroup {
            name: None,
            channels: loose,
        });
    }
    groups.extend(state.categories().iter().map(|category| {
        ChannelGroup {
            name: Some(category.name.to_string()),
            channels: state
                .channels()
                .iter()
                .filter(|channel| channel.category_id == Some(category.id))
                .map(line)
                .collect(),
        }
    }));
    groups
}

/// Ligne d'un canal de la liste.
fn item(
    model: &AppModel,
    slot: &Slot,
    state: &ServerState,
    channel: &ChannelInfo,
    active_voice: Option<ChannelId>,
) -> ChannelItem {
    let in_voice = active_voice == Some(channel.id);
    let participants = voice::participants(state, channel.id, model.lang());
    ChannelItem {
        id: channel.id,
        name: channel.name.to_string(),
        kind: kind(&channel.kind),
        unread: badge(state.unread(channel.id)),
        mentions: badge(
            home::channel_activity(state, channel.id, model.interface.reply_notice).mentions(),
        ),
        // Salon vocal vide : aucun nombre, plutôt qu'un « 0 » (F180).
        count: match channel.kind {
            ChannelKind::Text => None,
            ChannelKind::Voice { .. } => {
                (!participants.is_empty()).then(|| participants.len().to_string())
            }
        },
        selected: slot.channel == Some(channel.id),
        participants,
        in_voice,
        shares: share::items(model, slot.id, state, channel.id, in_voice),
        // Un salon vocal cliqué est rejoint, ou ramène sa vue d'appel si
        // l'on y est déjà (F184).
        action: match channel.kind {
            ChannelKind::Text => Intent::SelectChannel(channel.id),
            ChannelKind::Voice { .. } => Intent::JoinVoice(channel.id),
        },
    }
}

pub(super) fn kind(kind: &ChannelKind) -> ChannelKindView {
    match kind {
        ChannelKind::Text => ChannelKindView::Text,
        ChannelKind::Voice { .. } => ChannelKindView::Voice,
    }
}
