//! Calm home (F171): busy voice rooms as large cards, the
//! other servers as pills.

use std::collections::HashSet;

use disvoice_protocol::ChannelId;

use super::super::home::Activity;
use super::super::home::live::{MAX_FACES, live_rooms, people};
use super::super::model::{AppModel, Slot};
use super::super::monogram::Monogram;
use super::super::states::ServerStates;
use super::home::{Listed, Online, voice_rooms};
use super::{CalmHomeView, LiveRoomView, ServerChipView, badge, server_items, voice};
use crate::i18n::{WelcomeLabel, WelcomeText};
use crate::servers::ServerId;
use crate::state::ServerState;

/// Calm home, under the title `title`, with `unread` unreads in all.
pub(super) fn view(
    model: &AppModel,
    states: &dyn ServerStates,
    listed: &[Listed],
    online: &[Online],
    unread: u64,
    title: String,
) -> CalmHomeView {
    let lang = model.lang();
    let rooms = online
        .iter()
        .flat_map(|(slot, state, _)| {
            voice_rooms(state)
                .into_iter()
                .map(|((channel, room), count)| ((*slot, *state, channel, room), count))
        })
        .collect();
    let live: Vec<LiveRoomView> = live_rooms(rooms)
        .into_iter()
        .map(|((slot, state, channel, room), _)| {
            live_room(model, states, slot, state, channel, room)
        })
        .collect();
    let busy: HashSet<ServerId> = live.iter().map(|room| room.server).collect();
    let others: Vec<ServerChipView> = listed
        .iter()
        .filter(|(slot, _)| !busy.contains(&slot.id))
        .map(|(slot, online)| chip(model, slot, *online))
        .collect();
    CalmHomeView {
        title,
        talking: WelcomeText::Talking(live.len()).text(lang),
        reading: WelcomeText::CalmReading(unread).text(lang),
        live,
        elsewhere: (!others.is_empty())
            .then(|| WelcomeLabel::ElsewhereUpToDate.text(lang).to_owned()),
        others,
    }
}

/// "Live" card of a busy voice room.
fn live_room(
    model: &AppModel,
    states: &dyn ServerStates,
    slot: &Slot,
    state: &ServerState,
    channel: ChannelId,
    room: String,
) -> LiveRoomView {
    let lang = model.lang();
    let mut faces = voice::participants(
        model,
        state,
        (slot.id, channel),
        voice::PriorityMark::Hidden,
    );
    let names = faces.iter().map(|face| face.name.clone()).collect();
    faces.truncate(MAX_FACES);
    let server_name = server_items::name(slot, Some(state));
    LiveRoomView {
        server: slot.id,
        channel,
        monogram: Monogram::of(&server_name),
        photo: model.server_photo_key(slot, Some(state)),
        room,
        server_name,
        faces,
        names: WelcomeText::People(people(names)).text(lang),
        joined: states.active_voice() == Some((slot.id, channel)),
    }
}

/// Pill of a server: initials, name and, if connected, its
/// unreads.
fn chip(model: &AppModel, slot: &Slot, online: Option<(&ServerState, Activity)>) -> ServerChipView {
    let state = online.map(|(state, _)| state);
    let name = server_items::name(slot, state);
    ServerChipView {
        server: slot.id,
        monogram: Monogram::of(&name),
        photo: model.server_photo_key(slot, state),
        name,
        unread: online.and_then(|(_, activity)| badge(activity.unread)),
    }
}
