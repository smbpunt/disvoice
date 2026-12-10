//! Accueil, logique pure (F151, F153, F167 à F171) : chiffres de
//! l'accueil, tri des cartes et canal ouvert par le clic sur une carte,
//! accueil calme ou non ; salons en direct, « On parle de vous » et
//! dernière visite dans les modules voisins. Rien ici ne lit le réseau :
//! les chiffres viennent des non-lus que le serveur compte déjà (F35,
//! F152).

pub(crate) mod live;
pub(crate) mod mentions;
pub(crate) mod visit;

use disvoice_protocol::ChannelId;

use super::interface_prefs::ReplyNotice;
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
    /// Non-lus qui me citent par `@pseudo`, et ceux qui répondent à un de
    /// mes messages si la case de F216 est cochée (F153, F168 à F171,
    /// F174, F177, F180 étendues).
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

    /// Mentions non lues, personnelles et `@tous` ensemble (F169).
    pub(crate) fn mentions(self) -> u64 {
        self.personal + self.everyone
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

/// Non-lus d'un canal ; les réponses à mes messages comptent avec les
/// mentions personnelles si elles me préviennent (F215, F216). Comme le
/// serveur, le client ne compte jamais un message dans les deux.
pub(crate) fn channel_activity(
    state: &ServerState,
    channel: ChannelId,
    replies: ReplyNotice,
) -> Activity {
    Activity {
        personal: state.unread_personal_mentions(channel)
            + replies.counted(state.unread_replies(channel)),
        everyone: state.unread_everyone_mentions(channel),
        unread: state.unread(channel),
    }
}

/// Canaux d'un serveur dans l'ordre de la liste affichée, avec leurs
/// non-lus. Le serveur les envoie déjà dans cet ordre : hors catégorie
/// d'abord, puis par position de catégorie, puis par position
/// (`ServerSnapshot` et `layout_changed`, docs/PROTOCOL.md).
pub(crate) fn channels_in_list_order(
    state: &ServerState,
    replies: ReplyNotice,
) -> Vec<(ChannelId, Activity)> {
    state
        .channels()
        .iter()
        .map(|channel| (channel.id, channel_activity(state, channel.id, replies)))
        .collect()
}

/// Non-lus d'un serveur : la somme de ceux de ses canaux.
pub(crate) fn server_activity(state: &ServerState, replies: ReplyNotice) -> Activity {
    channels_in_list_order(state, replies)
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

/// Non-lus au plus, tous serveurs connectés confondus, pour l'accueil
/// calme (F171).
pub(crate) const CALM_UNREAD_MAX: u64 = 10;

/// Accueil calme (F171) : aucune mention non lue et 10 non-lus au plus
/// sur l'ensemble des serveurs connectés.
pub(crate) fn is_calm(total: Activity) -> bool {
    total.mentions() == 0 && total.unread <= CALM_UNREAD_MAX
}

#[cfg(test)]
mod tests;
