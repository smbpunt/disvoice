//! Boutons et mots communs à plusieurs vues : un même mot français y a
//! une seule traduction, où qu'il s'affiche (F187).

use super::{Lang, en, fr};

/// Libellé commun à plusieurs vues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommonLabel {
    /// Abandonne la fenêtre ou l'action en cours.
    Cancel,
    /// Ferme une fenêtre ou un bandeau.
    Close,
    /// Confirme une action destructrice.
    Confirm,
    /// Valide une saisie (renommage, jeton admin).
    Validate,
    /// Crée une catégorie ou un canal.
    Create,
    /// Supprime un message, une catégorie ou un canal.
    Delete,
    /// Modifie un message.
    Edit,
    /// Renomme une catégorie ou un canal.
    Rename,
    /// Retire un serveur de la liste.
    Remove,
    /// Ouvre la page de réglages.
    Settings,
    /// Infobulle de « Plus d'options » en tête de la vue d'appel (R3) :
    /// bouton sans action pour l'instant, qui le dit.
    MoreOptionsSoon,
    /// Infobulle de mon avatar dans la barre du haut (R2) : sans action
    /// pour l'instant (édition du profil plus tard), ce qu'elle dit.
    ProfileSoon,
    /// Nom de l'application à côté du logo, en minuscules comme sur la
    /// maquette (F163, F164).
    AppName,
    /// A direct message refused by the server, without any other detail
    /// (F336): for a message and for a file.
    DirectUnavailable,
}

impl CommonLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::common::label(self),
            Lang::En => en::common::label(self),
        }
    }
}
