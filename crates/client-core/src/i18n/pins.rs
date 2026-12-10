//! Messages épinglés (F217 à F219) : actions sur un message, marque et
//! ligne d'épinglage dans le fil, liste de la colonne de droite et refus.

use super::{Lang, en, fr};

/// Libellé des épinglés.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinsLabel {
    /// Action d'un admin sur un message (F217).
    Pin,
    /// Action d'un admin sur un message épinglé (F217).
    Unpin,
    /// Marque d'un message épinglé dans le fil (F219).
    Pinned,
    /// Ligne discrète du fil quand un admin épingle (F219).
    Notice,
    /// Bouton de l'en-tête et titre de la liste (F218).
    Title,
    /// Liste sans épinglé (F218).
    Empty,
    /// Première page refusée ou perdue : rouvrir la liste la redemande.
    Unavailable,
    /// Épinglage refusé : le canal en a déjà 50 (F217).
    LimitReached,
}

impl PinsLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::pins::label(self),
            Lang::En => en::pins::label(self),
        }
    }
}

/// Phrase des épinglés, avec ses paramètres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinsText {
    /// Épinglage refusé, avec la raison.
    PinFailed(String),
    /// Désépinglage refusé, avec la raison.
    UnpinFailed(String),
    /// Liste refusée, avec la raison.
    ListFailed(String),
}

impl PinsText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::pins::text(self),
            Lang::En => en::pins::text(self),
        }
    }
}
