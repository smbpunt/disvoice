//! Home (F151, F153, F167 to F171): last visit, unreachable
//! servers, then the ordinary or calm home, computed by
//! `app::home`. Only connected and synchronized servers count in
//! the figures.

use disvoice_protocol::{ChannelId, ChannelKind};

use super::super::home::{self, Activity, Reach, Summary};
use super::super::model::{AppModel, Slot};
use super::super::states::ServerStates;
use super::{HomePage, HomeView, home_busy, home_calm};
use crate::app::model::photos::PhotoKey;
use crate::app::monogram::Monogram;
use crate::i18n::{ServersText, WelcomeText};
use crate::state::ServerState;

/// Added server and, if connected and synchronized, its state and
/// its unreads.
pub(super) type Listed<'a> = (&'a Slot, Option<(&'a ServerState, Activity)>);

/// Connected and synchronized server, with its unreads.
pub(super) type Online<'a> = (&'a Slot, &'a ServerState, Activity);

/// Home, from the unreads and the current voices of the added servers.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> HomeView {
    let listed = listed(model, states);
    let reaches: Vec<Reach> = listed
        .iter()
        .map(|(_, online)| match online {
            Some((_, activity)) => Reach::Online(*activity),
            None => Reach::Unreachable,
        })
        .collect();
    let summary = home::summary(&reaches);
    let online: Vec<Online> = listed
        .iter()
        .filter_map(|(slot, online)| online.map(|(state, activity)| (*slot, state, activity)))
        .collect();
    HomeView {
        last_visit: model
            .home
            .last_visit(model.zone)
            .map(|visit| WelcomeText::LastVisit(visit).text(model.lang())),
        unreachable: (summary.unreachable > 0)
            .then(|| ServersText::Unreachable(summary.unreachable).text(model.lang())),
        page: page(model, states, &listed, &online, summary),
    }
}

/// Calm home without mention and with few unreads, ordinary otherwise
/// (F171).
fn page(
    model: &AppModel,
    states: &dyn ServerStates,
    listed: &[Listed],
    online: &[Online],
    summary: Summary,
) -> HomePage {
    let name = nickname(model);
    if home::is_calm(summary.total) {
        let title = WelcomeText::Calm(name).text(model.lang());
        let unread = summary.total.unread;
        HomePage::Calm(home_calm::view(
            model, states, listed, online, unread, title,
        ))
    } else {
        let title = WelcomeText::Greeting(name).text(model.lang());
        HomePage::Busy(home_busy::view(model, online, summary, title))
    }
}

fn listed<'a>(model: &'a AppModel, states: &'a dyn ServerStates) -> Vec<Listed<'a>> {
    model
        .slots
        .iter()
        .map(|slot| {
            let state = slot.is_online().then(|| states.state(slot.id)).flatten();
            (
                slot,
                state.map(|state| {
                    (
                        state,
                        home::server_activity(state, model.interface.reply_notice),
                    )
                }),
            )
        })
        .collect()
}

/// My avatar in the top bar (R2): that of the greeting's nickname;
/// none without a server.
pub(super) fn my_monogram(model: &AppModel) -> Option<Monogram> {
    (!model.slots.is_empty()).then(|| Monogram::of(&nickname(model)))
}

/// My picture in the top bar (R2, F300): that of the greeting's server,
/// once in memory.
pub(super) fn my_photo(model: &AppModel, states: &dyn ServerStates) -> Option<PhotoKey> {
    let server = model.slots.first()?.id;
    let state = states.state(server)?;
    model.photo_key(state, (server, state.user_id()), None)
}

/// Greeting nickname: that of the first server of the list (F167).
fn nickname(model: &AppModel) -> String {
    model
        .slots
        .first()
        .map(|slot| slot.saved.nickname.to_string())
        .unwrap_or_default()
}

/// Voice rooms of a server in list order, with their name and
/// the number of their participants.
pub(super) fn voice_rooms(state: &ServerState) -> Vec<((ChannelId, String), usize)> {
    state
        .channels()
        .iter()
        .filter(|channel| matches!(channel.kind, ChannelKind::Voice { .. }))
        .map(|channel| {
            let count = state.voice_participants(channel.id).len();
            ((channel.id, channel.name.to_string()), count)
        })
        .collect()
}
