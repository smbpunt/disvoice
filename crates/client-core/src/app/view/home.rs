//! Accueil (F151, F153, F167 à F171) : dernière visite, serveurs
//! injoignables, puis l'accueil ordinaire ou calme, calculés par
//! `app::home`. Seuls les serveurs connectés et synchronisés comptent dans
//! les chiffres.

use disvoice_protocol::{ChannelId, ChannelKind};

use super::super::home::{self, Activity, Reach, Summary};
use super::super::model::{AppModel, Slot};
use super::super::states::ServerStates;
use super::{HomePage, HomeView, home_busy, home_calm};
use crate::app::monogram::Monogram;
use crate::i18n::{ServersText, WelcomeText};
use crate::state::ServerState;

/// Serveur ajouté et, s'il est connecté et synchronisé, son état et
/// ses non-lus.
pub(super) type Listed<'a> = (&'a Slot, Option<(&'a ServerState, Activity)>);

/// Serveur connecté et synchronisé, avec ses non-lus.
pub(super) type Online<'a> = (&'a Slot, &'a ServerState, Activity);

/// Accueil, d'après les non-lus et les vocaux actuels des serveurs ajoutés.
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

/// Accueil calme sans mention et avec peu de non-lus, ordinaire sinon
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

/// Mon avatar dans la barre du haut (R2) : celui du pseudo du bonjour ;
/// aucun sans serveur.
pub(super) fn my_monogram(model: &AppModel) -> Option<Monogram> {
    (!model.slots.is_empty()).then(|| Monogram::of(&nickname(model)))
}

/// Pseudo du bonjour : celui du premier serveur de la liste (F167).
fn nickname(model: &AppModel) -> String {
    model
        .slots
        .first()
        .map(|slot| slot.saved.nickname.to_string())
        .unwrap_or_default()
}

/// Salons vocaux d'un serveur dans l'ordre de la liste, avec leur nom et
/// le nombre de leurs participants.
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
