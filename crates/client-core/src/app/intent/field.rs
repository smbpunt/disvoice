//! Champs de saisie de l'application : limite, plusieurs lignes, masque.

use disvoice_protocol::{
    ADMIN_TOKEN_BYTES, MAX_MESSAGE_CHARS, MAX_NAME_CHARS, MAX_PASSWORD_CHARS, MAX_SEARCH_CHARS,
};

use super::super::TextField;
use super::super::library::MAX_FOLDER_NAME_CHARS;

/// Champ de saisie de l'application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    /// Ajout d'un serveur : hôte.
    Host,
    /// Ajout d'un serveur : port.
    Port,
    /// Ajout d'un serveur : pseudo.
    Nickname,
    /// Ajout d'un serveur : mot de passe du serveur, facultatif.
    Password,
    /// Mot de passe redemandé pour un serveur déjà ajouté.
    PromptPassword,
    /// Message en cours d'écriture ou de modification.
    Composer,
    /// Chemin du fichier d'identité à exporter ou importer (F03).
    IdentityPath,
    /// Jeton admin du premier démarrage (F42).
    AdminToken,
    /// Administration : nom d'une nouvelle catégorie.
    NewCategory,
    /// Administration : nom d'un nouveau canal.
    NewChannel,
    /// Administration : nouveau nom d'une catégorie ou d'un canal.
    Rename,
    /// Administration : nom du serveur.
    ServerName,
    /// Administration : nouveau mot de passe du serveur.
    ServerPassword,
    /// Administration : durée de bannissement saisie (ex. « 2h », « 3j »).
    BanDuration,
    /// « Vos serveurs » : nom du dossier en cours de renommage (F176).
    FolderName,
    /// Recherche du sélecteur d'emojis (F203).
    EmojiSearch,
    /// Barre de recherche de l'en-tête du chat (F220).
    Search,
}

impl Field {
    /// Tous les champs.
    pub const ALL: [Field; 17] = [
        Field::Host,
        Field::Port,
        Field::Nickname,
        Field::Password,
        Field::PromptPassword,
        Field::Composer,
        Field::IdentityPath,
        Field::AdminToken,
        Field::NewCategory,
        Field::NewChannel,
        Field::Rename,
        Field::ServerName,
        Field::ServerPassword,
        Field::BanDuration,
        Field::FolderName,
        Field::EmojiSearch,
        Field::Search,
    ];

    /// Nombre maximal de caractères saisissables.
    pub fn max_chars(self) -> Option<usize> {
        match self {
            Field::Port => Some(5),
            Field::Password | Field::PromptPassword | Field::ServerPassword => {
                Some(MAX_PASSWORD_CHARS)
            }
            Field::Composer => Some(MAX_MESSAGE_CHARS),
            Field::AdminToken => Some(ADMIN_TOKEN_BYTES * 2),
            Field::NewCategory | Field::NewChannel | Field::Rename | Field::ServerName => {
                Some(MAX_NAME_CHARS)
            }
            Field::BanDuration => Some(16),
            Field::FolderName => Some(MAX_FOLDER_NAME_CHARS),
            Field::EmojiSearch => Some(MAX_EMOJI_SEARCH_CHARS),
            Field::Search => Some(MAX_SEARCH_CHARS),
            Field::Host | Field::Nickname | Field::IdentityPath => None,
        }
    }

    /// Le champ accepte-t-il plusieurs lignes (zone d'écriture, F197) ?
    pub fn multiline(self) -> bool {
        match self {
            Field::Composer => true,
            Field::Host
            | Field::Port
            | Field::Nickname
            | Field::Password
            | Field::PromptPassword
            | Field::IdentityPath
            | Field::AdminToken
            | Field::NewCategory
            | Field::NewChannel
            | Field::Rename
            | Field::ServerName
            | Field::ServerPassword
            | Field::BanDuration
            | Field::FolderName
            | Field::EmojiSearch
            | Field::Search => false,
        }
    }

    /// Empty content of this field, with its limit, lines and mask: the
    /// one the interface edits.
    pub fn empty_text(self) -> TextField {
        let field = if self.multiline() {
            TextField::multiline(self.max_chars())
        } else {
            TextField::new(self.max_chars())
        };
        if self.masked() {
            field.with_mask()
        } else {
            field
        }
    }

    /// Le texte est-il masqué à l'écran (mot de passe) ?
    pub fn masked(self) -> bool {
        match self {
            Field::Password | Field::PromptPassword | Field::ServerPassword => true,
            Field::Host
            | Field::Port
            | Field::Nickname
            | Field::Composer
            | Field::IdentityPath
            | Field::AdminToken
            | Field::NewCategory
            | Field::NewChannel
            | Field::Rename
            | Field::ServerName
            | Field::BanDuration
            | Field::FolderName
            | Field::EmojiSearch
            | Field::Search => false,
        }
    }
}

/// Caractères au plus de la recherche du sélecteur d'emojis : un nom court
/// de GitHub n'en a jamais autant.
const MAX_EMOJI_SEARCH_CHARS: usize = 40;
