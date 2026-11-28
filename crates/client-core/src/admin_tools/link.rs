//! Ce dont les outils ont besoin du serveur, en petits traits : la vraie
//! connexion ([`ManagerLink`](super::ManagerLink)) et le faux des tests les
//! implémentent. Les droits sont vérifiés par le serveur, jamais ici.

use std::future::Future;

use disvoice_protocol::{
    BanDuration, ConfigRevision, ConfigText, DeletionPolicy, ErrorCode, OnlineUser, PublicKey,
    UserId,
};

use crate::requests::{ConfigOutcome, ServerConfig};
use crate::servers::ConnectionStatus;

/// Échec d'une requête d'outil.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    /// Le serveur a refusé la requête (droits, suppressions, révision…).
    #[error("refusé par le serveur : {0:?}")]
    Rejected(ErrorCode),
    /// Pas connecté au serveur : état de la connexion.
    #[error("pas connecté au serveur : {0:?}")]
    Unavailable(ConnectionStatus),
    /// La connexion a été coupée avant la réponse.
    #[error("connexion coupée avant la réponse")]
    Interrupted,
    /// Le serveur a accepté la requête sans envoyer la réponse attendue.
    #[error("réponse du serveur non reçue")]
    NoResponse,
}

/// Utilisateurs connectés, vus par cette session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Presence {
    /// Cette session.
    pub me: UserId,
    /// Connectés, par identifiant.
    pub users: Vec<OnlineUser>,
}

/// Configuration du serveur en TOML (F87 à F89).
pub trait ConfigLink {
    /// Configuration courante et sa révision.
    fn get_config(&mut self) -> impl Future<Output = Result<ServerConfig, LinkError>> + Send;

    /// Ce qu'appliquer `toml` changerait, sans rien modifier.
    fn plan_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
    ) -> impl Future<Output = Result<ConfigOutcome, LinkError>> + Send;

    /// Applique `toml`, en entier ou pas du tout.
    fn apply_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
        deletions: DeletionPolicy,
    ) -> impl Future<Output = Result<ConfigOutcome, LinkError>> + Send;
}

/// Modération (F90).
pub trait ModerationLink {
    /// Expulse un utilisateur connecté.
    fn kick(&mut self, user_id: UserId) -> impl Future<Output = Result<(), LinkError>> + Send;

    /// Bannit un utilisateur.
    fn ban(
        &mut self,
        user_id: UserId,
        duration: BanDuration,
    ) -> impl Future<Output = Result<(), LinkError>> + Send;

    /// Lève le bannissement d'une identité.
    fn unban(
        &mut self,
        public_key: PublicKey,
    ) -> impl Future<Output = Result<(), LinkError>> + Send;
}

/// Qui est connecté, et qui est cette session.
pub trait PresenceLink {
    /// Clé publique de l'identité de cette session : de quoi expliquer
    /// comment la déclarer admin.
    fn public_key(&self) -> PublicKey;

    /// Utilisateurs connectés.
    fn presence(&mut self) -> impl Future<Output = Result<Presence, LinkError>> + Send;
}

/// Tout ce dont les outils d'administration ont besoin.
pub trait AdminLink: ConfigLink + ModerationLink + PresenceLink {}

impl<T: ConfigLink + ModerationLink + PresenceLink> AdminLink for T {}
