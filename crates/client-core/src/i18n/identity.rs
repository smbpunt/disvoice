//! Onglet « Identité » des réglages (F03, F63) et jeton admin du premier
//! démarrage (F42).

use super::{Lang, en, fr};

/// Libellé de l'onglet « Identité » et de la carte du jeton admin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityLabel {
    /// Explication de l'identité (F63) : à quoi sert le fichier, titre.
    PurposeTitle,
    /// À quoi sert le fichier, texte.
    Purpose,
    /// Ce qu'on perd sans lui, titre.
    LossTitle,
    /// Ce qu'on perd sans lui, texte.
    Loss,
    /// Où le garder, titre.
    KeepTitle,
    /// Où le garder, texte.
    Keep,
    /// Champ du chemin du fichier d'identité.
    Path,
    /// Sélecteur du fichier à écrire.
    PickExport,
    /// Sélecteur du fichier à lire.
    PickImport,
    /// Bouton d'export de l'identité.
    Export,
    /// Bouton d'import de l'identité.
    Import,
    /// Confirmation de l'import.
    Replace,
    /// Titre de la carte du jeton admin (F42).
    BecomeAdmin,
    /// Explication du jeton admin.
    TokenHelp,
    /// Champ du jeton admin.
    TokenField,
}

impl IdentityLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::identity::label(self),
            Lang::En => en::identity::label(self),
        }
    }
}

/// Phrase de l'onglet « Identité », avec ses paramètres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityText {
    /// Clé publique de l'identité, en capitales (F63).
    PublicKey(String),
}

impl IdentityText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::identity::text(self),
            Lang::En => en::identity::text(self),
        }
    }
}
