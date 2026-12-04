//! Liste des canaux par catégories (F10, F11), avec les participants des
//! canaux vocaux (F12), les non-lus par canal (F35) et, à part, ceux qui me
//! mentionnent (F115).

use disvoice_protocol::{ChannelId, ChannelInfo, ChannelKind};

use super::super::intent::Intent;
use super::super::model::{AppModel, Slot};
use super::{ChannelGroup, ChannelItem, ChannelKindView, badge, share, voice};
use crate::state::ServerState;

/// Canaux hors catégorie d'abord, puis chaque catégorie dans l'ordre,
/// même vide.
pub(super) fn groups(
    model: &AppModel,
    slot: &Slot,
    state: &ServerState,
    active_voice: Option<ChannelId>,
) -> Vec<ChannelGroup> {
    let item = |channel: &ChannelInfo| {
        let in_voice = active_voice == Some(channel.id);
        ChannelItem {
            id: channel.id,
            name: channel.name.to_string(),
            kind: kind(&channel.kind),
            unread: badge(state.unread(channel.id)),
            mentions: badge(state.unread_mentions(channel.id)),
            selected: slot.channel == Some(channel.id),
            participants: voice::participants(model, slot.id, state, channel.id),
            in_voice,
            shares: share::items(model, slot.id, state, channel.id, in_voice),
            action: match channel.kind {
                ChannelKind::Text => Intent::SelectChannel(channel.id),
                ChannelKind::Voice { .. } => Intent::JoinVoice(channel.id),
            },
        }
    };
    let loose: Vec<ChannelItem> = state
        .channels()
        .iter()
        .filter(|channel| channel.category_id.is_none())
        .map(item)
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
                .map(item)
                .collect(),
        }
    }));
    groups
}

pub(super) fn kind(kind: &ChannelKind) -> ChannelKindView {
    match kind {
        ChannelKind::Text => ChannelKindView::Text,
        ChannelKind::Voice { .. } => ChannelKindView::Voice,
    }
}
