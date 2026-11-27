//! Liste des canaux par catégories (F10, F11), avec les participants des
//! canaux vocaux (F12) et les non-lus par canal (F35).

use disvoice_protocol::{ChannelId, ChannelInfo, ChannelKind};

use super::{ChannelGroup, ChannelItem, ChannelKindView, badge};
use crate::state::ServerState;

/// Canaux hors catégorie d'abord, puis chaque catégorie dans l'ordre,
/// même vide.
pub(super) fn groups(state: &ServerState, selected: Option<ChannelId>) -> Vec<ChannelGroup> {
    let item = |channel: &ChannelInfo| channel_item(state, channel, selected);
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

fn channel_item(
    state: &ServerState,
    channel: &ChannelInfo,
    selected: Option<ChannelId>,
) -> ChannelItem {
    ChannelItem {
        id: channel.id,
        name: channel.name.to_string(),
        kind: kind(&channel.kind),
        unread: badge(state.unread(channel.id)),
        selected: selected == Some(channel.id),
        participants: participants(state, channel.id),
    }
}

/// Pseudos des présents dans un canal vocal, sans le rejoindre (F12).
fn participants(state: &ServerState, channel: ChannelId) -> Vec<String> {
    state
        .voice_participants(channel)
        .into_iter()
        .map(|user| {
            state
                .users()
                .iter()
                .find(|online| online.user_id == user)
                .map_or_else(|| format!("#{user}"), |online| online.nickname.to_string())
        })
        .collect()
}

pub(super) fn kind(kind: &ChannelKind) -> ChannelKindView {
    match kind {
        ChannelKind::Text => ChannelKindView::Text,
        ChannelKind::Voice { .. } => ChannelKindView::Voice,
    }
}
