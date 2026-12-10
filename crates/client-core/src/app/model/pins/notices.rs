//! Lignes « Un message a été épinglé. » du fil affiché (F219), en logique
//! pure. Elles ne sont pas des messages du canal : elles n'entrent pas dans
//! la fenêtre de messages, ne comptent pas comme non-lues, et disparaissent
//! quand le fil change ou se recharge.

use std::collections::BTreeSet;

use disvoice_protocol::{ChannelId, MessageId};

use crate::servers::ServerId;

/// Lignes d'épinglage du fil affiché et messages supprimés depuis son
/// ouverture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PinNotices {
    /// Chat dont c'est le fil.
    place: Option<(ServerId, ChannelId)>,
    /// Une ligne par épinglage, placée après le message le plus récent
    /// chargé à ce moment.
    after: Vec<MessageId>,
    /// Messages supprimés : un épinglage annoncé après leur suppression
    /// (limite connue du protocole) est ignoré.
    gone: BTreeSet<MessageId>,
}

impl PinNotices {
    /// Le fil a changé ou s'est rechargé : plus aucune ligne.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Fil de `place`, vidé s'il était celui d'un autre chat.
    fn at(&mut self, place: (ServerId, ChannelId)) -> &mut Self {
        if self.place != Some(place) {
            *self = Self {
                place: Some(place),
                ..Self::default()
            };
        }
        self
    }

    /// Un admin a épinglé un message : une ligne après `last`, le message
    /// le plus récent du fil.
    pub(crate) fn pinned(&mut self, place: (ServerId, ChannelId), last: MessageId) {
        self.at(place).after.push(last);
    }

    /// Message supprimé dans le fil affiché (l'appelant ne passe que
    /// celui-là : une suppression ailleurs ne vide pas ses lignes).
    pub(crate) fn deleted(&mut self, place: (ServerId, ChannelId), id: MessageId) {
        self.at(place).gone.insert(id);
    }

    /// Ce message a-t-il été supprimé dans le fil affiché ?
    pub(crate) fn is_gone(&self, place: (ServerId, ChannelId), id: MessageId) -> bool {
        self.place == Some(place) && self.gone.contains(&id)
    }

    /// Nombre de lignes à montrer sous le message `id`, dont le message
    /// chargé suivant est `next` : celles placées après lui ou après un
    /// message disparu depuis, qui le suivait.
    pub(crate) fn under(
        &self,
        place: (ServerId, ChannelId),
        id: MessageId,
        next: Option<MessageId>,
    ) -> usize {
        if self.place != Some(place) {
            return 0;
        }
        self.after
            .iter()
            .filter(|after| **after >= id && next.is_none_or(|next| **after < next))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(server: u32) -> (ServerId, ChannelId) {
        (ServerId(server), ChannelId::new(3).expect("canal"))
    }

    fn id(id: u64) -> MessageId {
        MessageId::new(id).expect("identifiant")
    }

    /// Une ligne s'affiche sous le message après lequel elle est placée,
    /// ou sous le précédent si celui-ci a disparu ; rien pour un autre fil.
    #[test]
    fn a_notice_follows_its_message() {
        let (here, other) = (place(1), place(2));
        let mut notices = PinNotices::default();
        notices.pinned(here, id(10));
        notices.pinned(here, id(10));
        notices.pinned(here, id(12));
        assert_eq!(notices.under(here, id(10), Some(id(11))), 2);
        assert_eq!(notices.under(here, id(11), Some(id(13))), 1);
        assert_eq!(notices.under(here, id(13), None), 0);
        assert_eq!(notices.under(other, id(10), None), 0);
        notices.deleted(here, id(4));
        assert_eq!(notices.under(here, id(10), Some(id(11))), 2);
        assert!(notices.is_gone(here, id(4)));
        assert!(!notices.is_gone(other, id(4)));
    }
}
