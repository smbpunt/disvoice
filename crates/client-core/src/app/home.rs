//! Accueil, logique pure (F151, F153) : chiffres du récap « À lire », tri
//! des « Serveurs les plus actifs » et canal ouvert par le clic sur une
//! carte. Rien ici ne lit le réseau : les chiffres viennent des non-lus
//! que le serveur compte déjà (F35, F152).

use disvoice_protocol::ChannelId;

use crate::state::ServerState;

/// Nombre maximal de cartes « Serveurs les plus actifs » (F153).
pub(crate) const MAX_CARDS: usize = 5;

/// Non-lus d'un canal ou d'un serveur.
///
/// L'ordre des champs fait l'ordre d'activité (F153) : mentions
/// personnelles, puis mentions `@tous`, puis non-lus. La comparaison dérivée
/// les compare dans cet ordre.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Activity {
    /// Non-lus qui me citent par `@pseudo`.
    pub(crate) personal: u64,
    /// Non-lus qui portent `@tous`.
    pub(crate) everyone: u64,
    /// Tous les non-lus.
    pub(crate) unread: u64,
}

impl Activity {
    /// Somme de deux activités.
    fn plus(self, other: Self) -> Self {
        Self {
            personal: self.personal + other.personal,
            everyone: self.everyone + other.everyone,
            unread: self.unread + other.unread,
        }
    }

    /// Au moins un message non lu.
    pub(crate) fn has_unread(self) -> bool {
        self.unread > 0
    }
}

/// Ce que l'accueil sait d'un serveur ajouté.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    /// Connecté et synchronisé : ses non-lus comptent.
    Online(Activity),
    /// Hors ligne ou en connexion : « injoignable », hors des chiffres.
    Unreachable,
}

/// Chiffres du récap « À lire » (F151).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Summary {
    /// Serveurs connectés avec au moins un non-lu.
    pub(crate) active_servers: u64,
    /// Non-lus et mentions, tous serveurs connectés confondus.
    pub(crate) total: Activity,
    /// Serveurs hors ligne ou en connexion.
    pub(crate) unreachable: u64,
}

impl Summary {
    /// « Tout est lu » : tous les chiffres du récap sont à zéro.
    pub(crate) fn all_read(&self) -> bool {
        self.active_servers == 0 && self.total == Activity::default()
    }
}

/// Récap « À lire » : seuls les serveurs connectés comptent, les autres
/// sont comptés à part comme injoignables (F151).
pub(crate) fn summary(servers: &[Reach]) -> Summary {
    servers
        .iter()
        .fold(Summary::default(), |summary, reach| match reach {
            Reach::Online(activity) => Summary {
                active_servers: summary.active_servers + u64::from(activity.has_unread()),
                total: summary.total.plus(*activity),
                ..summary
            },
            Reach::Unreachable => Summary {
                unreachable: summary.unreachable + 1,
                ..summary
            },
        })
}

/// Classe par activité décroissante ; à égalité, l'ordre reçu (ordre de la
/// barre, ou de la liste des canaux) est gardé : le tri est stable.
fn ranked<T>(mut items: Vec<(T, Activity)>) -> Vec<(T, Activity)> {
    items.sort_by(|(_, left), (_, right)| right.cmp(left));
    items
}

/// « Serveurs les plus actifs » (F153) : serveurs avec au moins un non-lu,
/// donnés dans l'ordre de la liste, triés, 5 au plus.
pub(crate) fn most_active<T>(servers: Vec<(T, Activity)>) -> Vec<(T, Activity)> {
    let mut active = ranked(
        servers
            .into_iter()
            .filter(|(_, activity)| activity.has_unread())
            .collect(),
    );
    active.truncate(MAX_CARDS);
    active
}

/// Canal ouvert par le clic sur une carte (F153), parmi les canaux donnés
/// dans l'ordre de la liste : le plus actif, le premier à égalité. Aucun,
/// si plus rien n'est à lire (tout a été lu depuis l'affichage de la
/// carte) : le serveur s'ouvre alors comme depuis « Vos serveurs ».
pub(crate) fn best_channel<T>(channels: Vec<(T, Activity)>) -> Option<T> {
    ranked(channels)
        .into_iter()
        .find(|(_, activity)| activity.has_unread())
        .map(|(channel, _)| channel)
}

/// Non-lus d'un canal.
fn channel_activity(state: &ServerState, channel: ChannelId) -> Activity {
    Activity {
        personal: state.unread_personal_mentions(channel),
        everyone: state.unread_everyone_mentions(channel),
        unread: state.unread(channel),
    }
}

/// Canaux d'un serveur dans l'ordre de la liste affichée, avec leurs
/// non-lus. Le serveur les envoie déjà dans cet ordre : hors catégorie
/// d'abord, puis par position de catégorie, puis par position
/// (`ServerSnapshot` et `layout_changed`, docs/PROTOCOL.md).
pub(crate) fn channels_in_list_order(state: &ServerState) -> Vec<(ChannelId, Activity)> {
    state
        .channels()
        .iter()
        .map(|channel| (channel.id, channel_activity(state, channel.id)))
        .collect()
}

/// Non-lus d'un serveur : la somme de ceux de ses canaux.
pub(crate) fn server_activity(state: &ServerState) -> Activity {
    channels_in_list_order(state)
        .into_iter()
        .fold(Activity::default(), |total, (_, activity)| {
            total.plus(activity)
        })
}

/// Nombre de personnes en vocal sur un serveur, soi compris.
pub(crate) fn in_voice(state: &ServerState) -> usize {
    state
        .channels()
        .iter()
        .map(|channel| state.voice_participants(channel.id).len())
        .sum()
}

#[cfg(test)]
mod tests;
