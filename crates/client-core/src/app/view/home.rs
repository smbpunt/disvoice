//! Accueil (F150, F151, F153) : récap « À lire », serveurs injoignables et
//! cartes des « Serveurs les plus actifs », calculés par `app::home`.

use super::super::home::{self, Activity, Reach};
use super::super::model::{AppModel, Slot};
use super::super::states::ServerStates;
use super::sidebar;
use crate::i18n::{Lang, ServersText};
use crate::servers::ServerId;
use crate::state::ServerState;

/// Écran d'accueil, quand au moins un serveur est dans la barre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeView {
    /// Récap « À lire ».
    pub reading: ReadingView,
    /// « {n} serveur(s) injoignable(s) », s'il y en a.
    pub unreachable: Option<String>,
    /// « Serveurs les plus actifs », 5 au plus, déjà triés ; vide quand
    /// tout est lu.
    pub cards: Vec<HomeCardView>,
}

/// Récap « À lire » (F151).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadingView {
    /// « Tout est lu ».
    AllRead,
    /// Chiffres des serveurs connectés.
    Figures {
        /// « Serveurs actifs ».
        active_servers: u64,
        /// « Messages non lus ».
        unread: u64,
        /// « Mentions @tous ».
        everyone_mentions: u64,
        /// « Mentions personnelles ».
        personal_mentions: u64,
    },
}

/// Carte d'un des serveurs les plus actifs (F153) ; un clic envoie
/// [`Intent::OpenHomeCard`](super::super::intent::Intent::OpenHomeCard).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeCardView {
    /// Serveur.
    pub server: ServerId,
    /// Nom du serveur.
    pub name: String,
    /// Messages non lus.
    pub unread: u64,
    /// Mentions personnelles non lues.
    pub personal_mentions: u64,
    /// Mentions `@tous` non lues.
    pub everyone_mentions: u64,
    /// « {n} en vocal », s'il y a quelqu'un en vocal.
    pub in_voice: Option<String>,
}

/// Serveur de la barre et, s'il est connecté et synchronisé, son état et
/// ses non-lus.
type Listed<'a> = (&'a Slot, Option<(&'a ServerState, Activity)>);

/// Accueil, d'après les non-lus actuels des serveurs de la barre.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> HomeView {
    let listed: Vec<Listed> = model
        .slots
        .iter()
        .map(|slot| {
            let state = slot.is_online().then(|| states.state(slot.id)).flatten();
            (
                slot,
                state.map(|state| (state, home::server_activity(state))),
            )
        })
        .collect();
    let reaches: Vec<Reach> = listed
        .iter()
        .map(|(_, online)| match online {
            Some((_, activity)) => Reach::Online(*activity),
            None => Reach::Unreachable,
        })
        .collect();
    let summary = home::summary(&reaches);
    let reading = if summary.all_read() {
        ReadingView::AllRead
    } else {
        ReadingView::Figures {
            active_servers: summary.active_servers,
            unread: summary.total.unread,
            everyone_mentions: summary.total.everyone,
            personal_mentions: summary.total.personal,
        }
    };
    let online = listed
        .into_iter()
        .filter_map(|(slot, online)| online.map(|(state, activity)| ((slot, state), activity)))
        .collect();
    HomeView {
        reading,
        unreachable: (summary.unreachable > 0)
            .then(|| ServersText::Unreachable(summary.unreachable).text(model.lang())),
        cards: home::most_active(online)
            .into_iter()
            .map(|((slot, state), activity)| card(slot, state, activity, model.lang()))
            .collect(),
    }
}

/// Carte d'un serveur actif (F153).
fn card(slot: &Slot, state: &ServerState, activity: Activity, lang: Lang) -> HomeCardView {
    HomeCardView {
        server: slot.id,
        name: sidebar::name(slot, Some(state)),
        unread: activity.unread,
        personal_mentions: activity.personal,
        everyone_mentions: activity.everyone,
        in_voice: match home::in_voice(state) {
            0 => None,
            count => Some(ServersText::InVoice(count).text(lang)),
        },
    }
}
