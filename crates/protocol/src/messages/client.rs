//! Messages envoyés par le client.

use serde::{Deserialize, Serialize};

use crate::types::binary::{AdminToken, ConfigRevision, PublicKey, Signature};
use crate::types::chat::{HistoryAnchor, SearchScope};
use crate::types::config::{ConfigText, DeletionPolicy};
use crate::types::emoji::Emoji;
use crate::types::ids::{CategoryId, ChannelId, MessageId, UserId};
use crate::types::model::{
    ChannelAudience, ChannelFormatting, ChannelType, HistoryMode, Role, SpeakingState,
};
use crate::types::share::{ShareAudio, SharePolicy, ShareSource};
use crate::types::text::{
    CategoryName, ChannelName, IceCandidateLine, MessageBody, Nickname, SearchQuery, ServerName,
    ServerPassword, SessionDescription,
};
use crate::types::values::{BanDuration, Bitrate, Position, RequestId};
use crate::types::voice::{MediaSession, SelfVoice, ServerMute};

/// Trame envoyée par le client : un numéro de requête et le message.
///
/// En JSON, les champs du message sont à plat à côté de `request_id` :
/// `{"request_id":1,"type":"leave_voice"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientFrame {
    /// Numéro choisi par le client, renvoyé dans l'erreur éventuelle.
    pub request_id: RequestId,
    /// Message proprement dit.
    #[serde(flatten)]
    pub message: ClientMessage,
}

/// Message du client vers le serveur, typé par le champ `type`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    // --- Connexion ---
    /// Réponse au défi de `hello` : premier et seul message accepté avant
    /// l'authentification.
    Auth {
        /// Version de protocole du client.
        protocol_version: u32,
        /// Clé publique de l'identité (F02).
        public_key: PublicKey,
        /// Pseudo demandé (unique sur le serveur, F04).
        nickname: Nickname,
        /// Mot de passe serveur ; `null` ou absent pour un serveur public.
        #[serde(default)]
        password: Option<ServerPassword>,
        /// Signature Ed25519 de `auth_payload(challenge)`.
        signature: Signature,
    },
    /// Saisie du jeton admin du premier démarrage (F42).
    RedeemAdminToken {
        /// Jeton affiché dans les logs du serveur.
        token: AdminToken,
    },

    // --- Catégories et canaux (admins, F13) ---
    /// Crée une catégorie en dernière position.
    CreateCategory {
        /// Nom de la catégorie.
        name: CategoryName,
    },
    /// Renomme une catégorie.
    RenameCategory {
        /// Catégorie visée.
        category_id: CategoryId,
        /// Nouveau nom.
        name: CategoryName,
    },
    /// Déplace une catégorie à une nouvelle position.
    MoveCategory {
        /// Catégorie visée.
        category_id: CategoryId,
        /// Nouvelle position (bornée au nombre de catégories).
        position: Position,
    },
    /// Supprime une catégorie ; ses canaux passent hors catégorie.
    DeleteCategory {
        /// Catégorie visée.
        category_id: CategoryId,
    },
    /// Crée un canal en dernière position de sa catégorie.
    CreateChannel {
        /// Catégorie parente ; `null` pour hors catégorie.
        category_id: Option<CategoryId>,
        /// Nom du canal.
        name: ChannelName,
        /// Vocal ou texte ; un canal vocal prend le débit par défaut.
        channel_type: ChannelType,
    },
    /// Renomme un canal.
    RenameChannel {
        /// Canal visé.
        channel_id: ChannelId,
        /// Nouveau nom.
        name: ChannelName,
    },
    /// Déplace un canal, éventuellement dans une autre catégorie.
    MoveChannel {
        /// Canal visé.
        channel_id: ChannelId,
        /// Catégorie de destination ; `null` pour hors catégorie.
        category_id: Option<CategoryId>,
        /// Position dans la catégorie de destination.
        position: Position,
    },
    /// Supprime un canal et son historique.
    DeleteChannel {
        /// Canal visé.
        channel_id: ChannelId,
    },
    /// Règle le débit audio d'un canal vocal (F26).
    SetChannelBitrate {
        /// Canal vocal visé.
        channel_id: ChannelId,
        /// Nouveau débit.
        bitrate: Bitrate,
    },
    /// Règle l'historique d'un canal (F53, F57).
    SetChannelHistory {
        /// Canal visé.
        channel_id: ChannelId,
        /// Nouveau réglage.
        history: HistoryMode,
    },
    /// Réserve un canal aux admins ou le rend à tous (F73).
    SetChannelAudience {
        /// Canal visé.
        channel_id: ChannelId,
        /// Nouveau réglage.
        audience: ChannelAudience,
    },
    /// Règle le droit de partager son écran d'un canal vocal (F119).
    SetChannelShare {
        /// Canal vocal visé.
        channel_id: ChannelId,
        /// Nouveau réglage.
        share: SharePolicy,
    },
    /// Active ou désactive la mise en forme du chat d'un canal (F199).
    SetChannelFormatting {
        /// Canal visé.
        channel_id: ChannelId,
        /// Nouveau réglage.
        formatting: ChannelFormatting,
    },

    // --- Vocal ---
    /// Rejoint un canal vocal ; quitte le précédent sur ce serveur (F07).
    JoinVoice {
        /// Canal vocal à rejoindre.
        channel_id: ChannelId,
        /// Micro et casque choisis, connus dès l'arrivée (F140).
        self_voice: SelfVoice,
    },
    /// Quitte le canal vocal courant.
    LeaveVoice,
    /// Change son état micro/casque pendant qu'on est en vocal (F140).
    SetSelfVoice {
        /// Nouvel état.
        state: SelfVoice,
    },
    /// Offre SDP du client (ouverture ou renégociation d'une session WebRTC).
    SdpOffer {
        /// Session visée.
        session: MediaSession,
        /// Description de session.
        sdp: SessionDescription,
    },
    /// Réponse SDP du client à une offre du serveur (renégociation).
    SdpAnswer {
        /// Session visée.
        session: MediaSession,
        /// Description de session.
        sdp: SessionDescription,
    },
    /// Candidat ICE local du client.
    IceCandidate {
        /// Session visée.
        session: MediaSession,
        /// Ligne de candidat.
        candidate: IceCandidateLine,
    },
    /// Le client commence ou arrête de parler (F25).
    SetSpeaking {
        /// Nouvel état.
        state: SpeakingState,
    },

    // --- Modération vocale (admins, F108 à F111) ---
    /// Coupe ou rétablit le micro d'un utilisateur, connecté ou non.
    ServerMute {
        /// Utilisateur visé.
        user_id: UserId,
        /// Coupé ou rétabli.
        state: ServerMute,
    },
    /// Déplace un utilisateur en vocal vers un autre canal vocal.
    MoveVoice {
        /// Utilisateur visé.
        user_id: UserId,
        /// Canal vocal de destination.
        channel_id: ChannelId,
    },
    /// Sort un utilisateur du vocal ; il reste connecté.
    RemoveFromVoice {
        /// Utilisateur visé.
        user_id: UserId,
    },

    // --- Partage d'écran (F117 à F124) ---
    /// Annonce un partage dans son canal vocal.
    StartShare {
        /// Écran entier ou fenêtre.
        source: ShareSource,
        /// Avec ou sans son.
        audio: ShareAudio,
    },
    /// Arrête son partage, ou celui d'un autre pour un admin.
    StopShare {
        /// Partageur.
        user_id: UserId,
    },
    /// Regarde ce partage ; remplace celui qu'on regardait.
    WatchShare {
        /// Partageur.
        user_id: UserId,
    },
    /// Ne regarde plus aucun partage.
    UnwatchShare,

    // --- Chat ---
    /// Envoie un message dans un canal (F30).
    SendMessage {
        /// Canal visé.
        channel_id: ChannelId,
        /// Texte tel qu'écrit.
        body: MessageBody,
        /// Message auquel il répond (F211) ; `null` ou absent : aucun.
        #[serde(default)]
        reply_to: Option<MessageId>,
    },
    /// Modifie un de ses messages (F33).
    EditMessage {
        /// Message visé.
        message_id: MessageId,
        /// Nouveau texte.
        body: MessageBody,
    },
    /// Supprime un message : le sien, ou n'importe lequel pour un admin (F33, F34).
    DeleteMessage {
        /// Message visé.
        message_id: MessageId,
    },
    /// Demande une page de 50 messages au plus, placée par son ancre
    /// (F32, F214) ; réponse `history`.
    FetchHistory {
        /// Canal visé.
        channel_id: ChannelId,
        /// Où commence la page.
        anchor: HistoryAnchor,
    },
    /// Marque un canal comme lu jusqu'à ce message inclus (F35).
    MarkRead {
        /// Canal visé.
        channel_id: ChannelId,
        /// Dernier message lu.
        message_id: MessageId,
    },
    /// Ajoute sa réaction à un message (F206).
    AddReaction {
        /// Message visé.
        message_id: MessageId,
        /// Emoji.
        emoji: Emoji,
    },
    /// Retire sa réaction d'un message (F206).
    RemoveReaction {
        /// Message visé.
        message_id: MessageId,
        /// Emoji.
        emoji: Emoji,
    },
    /// Retire cet emoji du message, pour tous (admins, F210).
    ClearReaction {
        /// Message visé.
        message_id: MessageId,
        /// Emoji.
        emoji: Emoji,
    },
    /// Demande qui a réagi avec cet emoji (F208) ; réponse `reactors`.
    FetchReactors {
        /// Message visé.
        message_id: MessageId,
        /// Emoji.
        emoji: Emoji,
    },
    /// Épingle un message (admins, F217).
    PinMessage {
        /// Message visé.
        message_id: MessageId,
    },
    /// Désépingle un message (admins, F217).
    UnpinMessage {
        /// Message visé.
        message_id: MessageId,
    },
    /// Demande une page de messages épinglés (F218) ; réponse `pins`.
    FetchPins {
        /// Canal visé.
        channel_id: ChannelId,
        /// Épinglés plus anciens que ce message ; `null` : les plus récents.
        before: Option<MessageId>,
    },
    /// Cherche dans les messages (F220, F221) ; réponse `search_results`.
    SearchMessages {
        /// Un canal ou tout le serveur.
        scope: SearchScope,
        /// Texte cherché.
        query: SearchQuery,
        /// Résultats plus anciens que ce message ; `null` : les plus récents.
        before: Option<MessageId>,
    },

    // --- Modération et administration (admins) ---
    /// Expulse un utilisateur connecté.
    Kick {
        /// Utilisateur visé.
        user_id: UserId,
    },
    /// Bannit une identité, définitivement ou pour une durée (F41).
    Ban {
        /// Utilisateur visé.
        user_id: UserId,
        /// Durée du bannissement.
        duration: BanDuration,
    },
    /// Lève le bannissement d'une identité (F90).
    Unban {
        /// Identité bannie.
        public_key: PublicKey,
    },
    /// Promeut ou rétrograde un utilisateur.
    SetRole {
        /// Utilisateur visé.
        user_id: UserId,
        /// Nouveau rôle.
        role: Role,
    },
    /// Renomme le serveur.
    SetServerName {
        /// Nouveau nom.
        name: ServerName,
    },
    /// Change le mot de passe serveur ; `null` rend le serveur public.
    SetServerPassword {
        /// Nouveau mot de passe.
        password: Option<ServerPassword>,
    },

    // --- Configuration (admins, F87 à F89) ---
    /// Demande la configuration courante ; réponse `config`.
    GetConfig,
    /// Demande ce qu'appliquer ce TOML changerait, sans rien modifier ;
    /// réponse `config_plan`.
    PlanConfig {
        /// Configuration voulue.
        toml: ConfigText,
        /// Révision reçue dans `config`.
        base_revision: ConfigRevision,
    },
    /// Applique ce TOML, en entier ou pas du tout ; réponse `config_applied`.
    ApplyConfig {
        /// Configuration voulue.
        toml: ConfigText,
        /// Révision reçue dans `config`.
        base_revision: ConfigRevision,
        /// Suppressions acceptées ou non (F89).
        deletions: DeletionPolicy,
    },
}
