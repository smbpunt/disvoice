//! Channel list by categories (F10, F11, F180), with the participants
//! of voice channels and their count (F12, F180), unreads per channel
//! (F35) and, apart, those that mention me (F115).

use disvoice_protocol::{ChannelId, ChannelInfo, ChannelKind};

use super::super::home;
use super::super::intent::{Intent, LevelTarget, NotifyIntent};
use super::super::model::{AppModel, Slot};
use super::{
    ChannelGroup, ChannelItem, ChannelKindView, badge, banner, music_card, share, voice,
    webcam_items,
};
use crate::notify;
use crate::state::ServerState;

/// Channels outside a category first, then each category in order,
/// even empty: the server's categories are kept (F180).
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

/// Row of a channel of the list.
fn item(
    model: &AppModel,
    slot: &Slot,
    state: &ServerState,
    channel: &ChannelInfo,
    active_voice: Option<ChannelId>,
) -> ChannelItem {
    let in_voice = active_voice == Some(channel.id);
    let participants = voice::participants(
        model,
        state,
        (slot.id, channel.id),
        voice::PriorityMark::Shown,
    );
    let activity = home::channel_activity(state, channel.id, model.counting(slot.id));
    let shares = share::items(model, slot.id, state, channel.id, in_voice);
    ChannelItem {
        id: channel.id,
        name: channel.name.to_string(),
        kind: kind(&channel.kind),
        unread: badge(activity.unread),
        mentions: badge(activity.mentions()),
        // Empty voice room: no number, rather than a "0" (F180).
        count: match channel.kind {
            ChannelKind::Text => None,
            ChannelKind::Voice { .. } => {
                (!participants.is_empty()).then(|| participants.len().to_string())
            }
        },
        selected: slot.channel == Some(channel.id),
        participants,
        in_voice,
        watch_all: share::watch_all(&shares),
        shares,
        music: music_card::mark(model, state, (slot.id, channel.id)),
        video: banner::video(state, channel.id, model.lang()),
        webcams: webcam_items::items(model, state, channel.id),
        // A clicked voice room is joined, or brings back its call view if
        // one is already in it (F184).
        action: match channel.kind {
            ChannelKind::Text => Intent::SelectChannel(channel.id),
            ChannelKind::Voice { .. } => Intent::JoinVoice(channel.id),
        },
        muted: !notify::counts(model.place_level(slot.id, state, channel.id)),
        level_menu: Intent::Notify(NotifyIntent::OpenMenu(LevelTarget::Place(channel.id))),
    }
}

pub(super) fn kind(kind: &ChannelKind) -> ChannelKindView {
    match kind {
        ChannelKind::Text => ChannelKindView::Text,
        ChannelKind::Voice { .. } => ChannelKindView::Voice,
    }
}
