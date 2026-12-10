//! Sélecteur d'emojis et infobulle « qui a réagi », en logique pure
//! (F203, F206, F208, F209).
//!
//! Le sélecteur ne montre qu'une catégorie à la fois, ou les résultats
//! bornés de sa recherche (repli de T56 : la mémoire suit le nombre
//! d'emojis distincts dessinés) ; rien n'est construit tant qu'il est
//! fermé. L'infobulle est ouverte tant que le curseur est sur la pastille
//! ou sur elle : deux faits tenus à part, car GPUI annonce l'entrée dans
//! l'infobulle avant la sortie de la pastille. Elle ne demande qui a réagi
//! qu'à son ouverture, une seule demande à la fois, et garde la réponse
//! tant qu'aucune réaction ne change cet emoji ; après un échec, un nouveau
//! survol redemande.

use disvoice_protocol::{ChannelId, Emoji, MessageId};

use super::emoji::{EmojiCategory, Entry, MAX_FOUND, find, in_category};
use super::field_text::{FieldText, Revisions};
use super::intent::{HoverSpot, PointerMove};
use crate::servers::ServerId;

/// Où va l'emoji choisi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickerTarget {
    /// Dans le brouillon, à la place du curseur (F203).
    Draft,
    /// En réaction à ce message (F206).
    Message(MessageId),
}

/// Sélecteur ouvert sur un canal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picker {
    pub(crate) place: (ServerId, ChannelId),
    pub(crate) target: PickerTarget,
    category: EmojiCategory,
    search: FieldText,
    /// Numéro de cette ouverture : le focus revient à la recherche à
    /// chaque ouverture, même sur le même champ.
    opened: u64,
}

impl Picker {
    /// Sélecteur ouvert sur la première catégorie, recherche vide.
    pub(crate) fn new(
        place: (ServerId, ChannelId),
        target: PickerTarget,
        revisions: &mut Revisions,
    ) -> Self {
        let search = FieldText::written("", revisions);
        Self {
            place,
            target,
            category: EmojiCategory::Smileys,
            opened: search.revision(),
            search,
        }
    }

    /// Numéro de cette ouverture.
    pub(crate) fn opened(&self) -> u64 {
        self.opened
    }

    /// Catégorie affichée quand rien n'est cherché.
    pub(crate) fn category(&self) -> EmojiCategory {
        self.category
    }

    /// Texte de la recherche.
    pub(crate) fn search(&self) -> &FieldText {
        &self.search
    }

    /// Une recherche est-elle en cours ?
    pub(crate) fn searching(&self) -> bool {
        !self.search.text().trim().is_empty()
    }

    /// Onglet choisi : la recherche est vidée.
    pub(crate) fn show(&mut self, category: EmojiCategory, revisions: &mut Revisions) {
        self.category = category;
        if !self.search.text().is_empty() {
            self.search.write("", revisions);
        }
    }

    /// Frappe dans la recherche.
    pub(crate) fn searched(&mut self, text: String) {
        self.search.edited(text);
    }

    /// Emojis montrés : les résultats de la recherche, [`MAX_FOUND`] au
    /// plus, ou la catégorie affichée.
    pub(crate) fn shown(&self) -> Vec<Entry> {
        if self.searching() {
            find(self.search.text(), MAX_FOUND)
        } else {
            in_category(self.category)
        }
    }
}

/// Pastille survolée : serveur, message et emoji.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TipKey {
    pub(crate) server: ServerId,
    pub(crate) message: MessageId,
    pub(crate) emoji: Emoji,
}

impl TipKey {
    pub(crate) fn new(server: ServerId, message: MessageId, emoji: Emoji) -> Self {
        Self {
            server,
            message,
            emoji,
        }
    }
}

/// Qui a réagi, d'après le serveur : 50 pseudos au plus et le total.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reactors {
    pub(crate) names: Vec<String>,
    pub(crate) total: u32,
}

/// Réponse du serveur pour une infobulle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    /// Demande en route ; `again` : une réaction a changé entre-temps, la
    /// réponse attendue sera déjà vieille, on redemandera à son arrivée.
    Asked { again: bool },
    /// Réponse arrivée.
    Known(Reactors),
    /// Demande refusée : un nouveau survol redemande.
    Failed,
}

/// Infobulle d'une pastille, ouverte ou gardée fermée avec sa réponse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tip {
    pub(crate) key: TipKey,
    on_chip: bool,
    on_tip: bool,
    pub(crate) answer: Answer,
}

impl Tip {
    /// Ouverte : le curseur est sur la pastille ou sur l'infobulle.
    pub(crate) fn open(&self) -> bool {
        self.on_chip || self.on_tip
    }
}

/// Sélecteur et infobulle du canal affiché.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ReactUi {
    pub(crate) picker: Option<Picker>,
    pub(crate) tip: Option<Tip>,
}

impl ReactUi {
    /// Infobulle ouverte, si elle est celle de cette pastille.
    pub(crate) fn open_tip(&self, key: TipKey) -> Option<&Tip> {
        self.tip.as_ref().filter(|tip| tip.open() && tip.key == key)
    }

    /// Le curseur entre sur une pastille ou son infobulle, ou en sort ;
    /// rend `true` s'il faut demander qui a réagi. Seule l'entrée sur une
    /// pastille crée une infobulle ; une annonce pour une autre infobulle
    /// que la gardée est ignorée.
    pub(crate) fn pointer(&mut self, key: TipKey, spot: HoverSpot, moved: PointerMove) -> bool {
        let inside = moved == PointerMove::Entered;
        let Some(tip) = self.tip.as_mut().filter(|tip| tip.key == key) else {
            if spot == HoverSpot::Chip && inside {
                self.tip = Some(Tip {
                    key,
                    on_chip: true,
                    on_tip: false,
                    answer: Answer::Asked { again: false },
                });
                return true;
            }
            return false;
        };
        let was_open = tip.open();
        match spot {
            HoverSpot::Chip => tip.on_chip = inside,
            HoverSpot::Tip => tip.on_tip = inside,
        }
        if !was_open && tip.open() && tip.answer == Answer::Failed {
            tip.answer = Answer::Asked { again: false };
            return true;
        }
        false
    }

    /// Réponse `reactors` : gardée si elle répond à l'infobulle de cette
    /// pastille, ignorée sinon (en retard pour un autre emoji) ; rend
    /// `true` s'il faut redemander, une réaction ayant changé entre-temps.
    pub(crate) fn reactors_arrived(&mut self, key: TipKey, reactors: Reactors) -> bool {
        let Some(tip) = self.tip.as_mut().filter(|tip| tip.key == key) else {
            return false;
        };
        if tip.answer == (Answer::Asked { again: true }) && tip.open() {
            tip.answer = Answer::Asked { again: false };
            return true;
        }
        tip.answer = Answer::Known(reactors);
        false
    }

    /// La demande pour cette pastille a échoué.
    pub(crate) fn reactors_failed(&mut self, key: TipKey) {
        if let Some(tip) = self.tip.as_mut().filter(|tip| tip.key == key) {
            tip.answer = Answer::Failed;
        }
    }

    /// Les réactions de cette pastille ont changé : rend `true` s'il faut
    /// redemander qui a réagi (infobulle ouverte sur une pastille qui reste,
    /// sans demande en route). Une infobulle fermée, ou dont la pastille
    /// disparaît, est oubliée.
    pub(crate) fn reactions_changed(&mut self, key: TipKey, gone: bool) -> bool {
        let Some(tip) = self.tip.as_mut().filter(|tip| tip.key == key) else {
            return false;
        };
        if !tip.open() || gone {
            self.tip = None;
            return false;
        }
        match tip.answer {
            Answer::Asked { .. } => {
                tip.answer = Answer::Asked { again: true };
                false
            }
            Answer::Known(_) | Answer::Failed => {
                tip.answer = Answer::Asked { again: false };
                true
            }
        }
    }

    /// Ce serveur se déconnecte ou se rafraîchit : son infobulle et son
    /// sélecteur sont oubliés, leurs pseudos et leur état n'étant plus sûrs.
    pub(crate) fn forget_server(&mut self, server: ServerId) {
        if self
            .tip
            .as_ref()
            .is_some_and(|tip| tip.key.server == server)
        {
            self.tip = None;
        }
        if self
            .picker
            .as_ref()
            .is_some_and(|picker| picker.place.0 == server)
        {
            self.picker = None;
        }
    }

    /// Message supprimé : son infobulle et son sélecteur se ferment.
    pub(crate) fn message_gone(&mut self, server: ServerId, message: MessageId) {
        let key = self.tip.as_ref().map(|tip| tip.key);
        if key.is_some_and(|key| key.server == server && key.message == message) {
            self.tip = None;
        }
        let target = self
            .picker
            .as_ref()
            .map(|picker| (picker.place.0, picker.target));
        if target == Some((server, PickerTarget::Message(message))) {
            self.picker = None;
        }
    }

    /// Ferme le sélecteur ; `false` s'il était fermé.
    pub(crate) fn close_picker(&mut self) -> bool {
        self.picker.take().is_some()
    }

    /// Le canal affiché change : sélecteur et infobulle se ferment.
    pub(crate) fn forget(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests;
