//! Erreurs du protocole : erreurs de validation des types et codes d'erreur
//! envoyés par le serveur.

use serde::{Deserialize, Serialize};

use crate::types::binary::ConfigRevision;
use crate::types::values::BanExpiry;

/// Valeur refusée à la construction d'un type validé.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ValidationError {
    /// Texte trop court (en caractères).
    #[error("{field} : au moins {min} caractère(s) attendu(s), {actual} reçu(s)")]
    TooShort {
        /// Nom du champ concerné.
        field: &'static str,
        /// Longueur minimale.
        min: usize,
        /// Longueur reçue.
        actual: usize,
    },
    /// Texte trop long (en caractères).
    #[error("{field} : au plus {max} caractère(s) attendu(s), {actual} reçu(s)")]
    TooLong {
        /// Nom du champ concerné.
        field: &'static str,
        /// Longueur maximale.
        max: usize,
        /// Longueur reçue.
        actual: usize,
    },
    /// Caractère de contrôle interdit (ou saut de ligne dans un texte sur une ligne).
    #[error("{field} : caractère de contrôle interdit")]
    ControlCharacter {
        /// Nom du champ concerné.
        field: &'static str,
    },
    /// Espaces en début ou en fin de texte, ou texte uniquement blanc.
    #[error("{field} : espaces superflus en début ou en fin")]
    Untrimmed {
        /// Nom du champ concerné.
        field: &'static str,
    },
    /// Nombre hors de l'intervalle autorisé.
    #[error("{field} : {actual} hors de l'intervalle {min}..={max}")]
    OutOfRange {
        /// Nom du champ concerné.
        field: &'static str,
        /// Borne basse incluse.
        min: u64,
        /// Borne haute incluse.
        max: u64,
        /// Valeur reçue.
        actual: u64,
    },
    /// Élément présent deux fois dans une liste qui n'en admet pas.
    #[error("{field} : doublon")]
    Duplicate {
        /// Nom du champ concerné.
        field: &'static str,
    },
    /// Encodage hexadécimal invalide ou de mauvaise longueur.
    #[error("{field} : {expected_bytes} octets attendus en hexadécimal")]
    InvalidHex {
        /// Nom du champ concerné.
        field: &'static str,
        /// Nombre d'octets attendus.
        expected_bytes: usize,
    },
    /// Texte qui n'est pas un emoji de la table, dans sa forme exacte (F205).
    #[error("{field} : emoji inconnu ou mal écrit")]
    NotAnEmoji {
        /// Nom du champ concerné.
        field: &'static str,
    },
}

/// Code d'erreur renvoyé par le serveur dans `ServerMessage::Error`.
///
/// En JSON, l'objet porte un champ `code` (ex. `{"code":"forbidden"}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum ErrorCode {
    /// Le client annonce une version de protocole différente de celle du serveur.
    UnsupportedVersion {
        /// Version parlée par le serveur.
        server_version: u32,
    },
    /// Trame illisible : JSON invalide, type inconnu ou valeur hors bornes.
    MalformedMessage,
    /// Un message autre que `auth` a été reçu avant l'authentification.
    AuthRequired,
    /// `auth` reçu alors que la session est déjà authentifiée.
    AlreadyAuthenticated,
    /// Signature du défi invalide ou clé publique invalide.
    AuthenticationFailed,
    /// Mot de passe serveur incorrect.
    WrongPassword,
    /// Serveur protégé et aucun mot de passe fourni (F66).
    PasswordRequired,
    /// Pseudo déjà lié à une autre identité (F04).
    NicknameTaken,
    /// L'identité est bannie (F41).
    Banned {
        /// Fin du bannissement.
        expiry: BanExpiry,
    },
    /// Nombre maximal d'utilisateurs connectés atteint.
    ServerFull,
    /// Trop de tentatives de connexion échouées depuis cette adresse IP.
    TooManyAttempts {
        /// Délai avant de pouvoir réessayer, en secondes.
        retry_after_secs: u64,
    },
    /// L'authentification n'a pas abouti dans le délai imparti.
    HandshakeTimeout,
    /// Action refusée par les droits, sur une cible que l'appelant voit :
    /// action réservée aux admins tentée par un membre (canaux, catégories,
    /// nom et mot de passe du serveur, configuration, rôles, expulsion et
    /// bannissement, message d'un autre supprimé, vocal ou partage d'un
    /// autre, emoji retiré pour tous, épingle) ;
    /// message d'un autre modifié, admin compris ; se couper, se déplacer
    /// ou se sortir soi-même du vocal ; partage d'écran refusé par le
    /// réglage du canal ; chat du canal réservé où l'on n'est qu'invité au
    /// vocal. Une cible que l'appelant ne voit pas répond [`Self::NotFound`].
    Forbidden,
    /// Canal, catégorie, message ou utilisateur introuvable.
    NotFound,
    /// Action impossible dans l'état courant (ex. offre SDP hors canal vocal,
    /// texte envoyé dans un canal qui n'accepte pas de chat).
    InvalidState,
    /// Jeton admin incorrect ou déjà utilisé (F42).
    InvalidAdminToken,
    /// Le canal porte déjà le nombre maximal de partages d'écran (F118).
    ShareLimitReached,
    /// Configuration TOML refusée (syntaxe, valeur hors bornes, identifiant
    /// inconnu ou en double, dernier admin retiré, `[network]` modifié).
    InvalidConfig {
        /// Ligne en cause, comptée à partir de 1 ; `null` si inconnue.
        line: Option<u32>,
        /// Raison, en clair.
        message: String,
    },
    /// L'état a changé depuis la révision de base du TOML.
    ConfigConflict {
        /// Révision courante.
        revision: ConfigRevision,
    },
    /// Le plan supprime quelque chose et les suppressions sont refusées (F89).
    DeletionsNotAllowed,
    /// La configuration courante dépasse la taille d'un `ConfigText`.
    ConfigTooLarge,
    /// Le message porte déjà 5 emojis différents (F209).
    ReactionLimitReached,
    /// Le canal porte déjà 50 messages épinglés (F217).
    PinLimitReached,
    /// Erreur interne du serveur.
    Internal,
}
