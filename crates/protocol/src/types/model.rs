//! Structures d'état partagées : rôles, canaux, utilisateurs, messages.

use serde::{Deserialize, Serialize};

use crate::types::chat::{PinState, Reply};
use crate::types::ids::{CategoryId, ChannelId, MessageId, UserId};
use crate::types::mention::MentionSet;
use crate::types::share::{ShareInfo, SharePolicy, VideoBitrate};
use crate::types::text::{CategoryName, ChannelName, MessageBody, Nickname, ServerName};
use crate::types::values::{BanExpiry, Bitrate, Position, Timestamp};
use crate::types::voice::{SelfVoice, ServerMute};

/// Rôle d'un utilisateur sur un serveur. En JSON : `"member"` ou `"admin"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Membre : rejoindre, parler, écrire, gérer ses propres messages.
    Member,
    /// Admin : tous les droits du tableau des rôles.
    Admin,
}

/// Accès au serveur. En JSON : `"public"` ou `"password_protected"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerAccess {
    /// Aucun mot de passe demandé.
    Public,
    /// Un mot de passe serveur est demandé à la connexion.
    PasswordProtected,
}

/// Type de canal demandé à la création (F11). En JSON : `"voice"` ou `"text"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelType {
    /// Canal vocal, avec son propre chat.
    Voice,
    /// Canal texte seul.
    Text,
}

/// Nature d'un canal existant, avec ses réglages propres.
///
/// En JSON : `{"type":"text"}` ou
/// `{"type":"voice","bitrate":64,"share":"everyone"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChannelKind {
    /// Canal vocal, son débit audio (F26) et son droit de partager (F119).
    Voice {
        /// Débit audio du canal.
        bitrate: Bitrate,
        /// Qui peut y partager son écran.
        share: SharePolicy,
    },
    /// Canal texte seul.
    Text,
}

impl ChannelKind {
    /// Type du canal, sans ses réglages.
    pub fn channel_type(self) -> ChannelType {
        match self {
            ChannelKind::Voice { .. } => ChannelType::Voice,
            ChannelKind::Text => ChannelType::Text,
        }
    }
}

/// Historique d'un canal (F53). En JSON : `"full"` ou `"since_join"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryMode {
    /// Tout l'historique est lisible par chacun.
    Full,
    /// Un utilisateur ne lit que les messages postés après son arrivée
    /// (F54) ; valeur par défaut.
    #[default]
    SinceJoin,
}

/// Qui voit un canal (F73). En JSON : `"everyone"` ou `"admins"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelAudience {
    /// Tous les utilisateurs ; valeur par défaut.
    #[default]
    Everyone,
    /// Réservé aux admins : pour un membre, le canal n'existe pas (F74).
    Admins,
}

/// Mise en forme du chat d'un canal (F199). En JSON : `"enabled"` ou
/// `"disabled"`. Le réglage ne touche aucun message : le client affiche le
/// texte brut ou mis en forme.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelFormatting {
    /// Texte mis en forme ; valeur par défaut.
    #[default]
    Enabled,
    /// Texte brut, signes compris (F200).
    Disabled,
}

/// Catégorie de canaux (F10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryInfo {
    /// Identifiant.
    pub id: CategoryId,
    /// Nom affiché.
    pub name: CategoryName,
    /// Position parmi les catégories.
    pub position: Position,
}

/// Canal, rangé dans une catégorie ou hors catégorie (F10, F11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInfo {
    /// Identifiant.
    pub id: ChannelId,
    /// Catégorie parente ; `null` pour un canal hors catégorie.
    pub category_id: Option<CategoryId>,
    /// Nom affiché.
    pub name: ChannelName,
    /// Vocal ou texte.
    pub kind: ChannelKind,
    /// Position parmi les canaux de la même catégorie.
    pub position: Position,
    /// Historique complet ou depuis l'arrivée (F53).
    pub history: HistoryMode,
    /// Tous, ou réservé aux admins (F73).
    pub audience: ChannelAudience,
    /// Mise en forme du chat, pour un canal texte comme vocal (F199).
    pub formatting: ChannelFormatting,
}

/// Utilisateur actuellement connecté au serveur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineUser {
    /// Identifiant.
    pub user_id: UserId,
    /// Pseudo.
    pub nickname: Nickname,
    /// Rôle.
    pub role: Role,
}

/// Présence d'un utilisateur dans un canal vocal (F12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceState {
    /// Utilisateur présent.
    pub user_id: UserId,
    /// Canal vocal rejoint.
    pub channel_id: ChannelId,
    /// Micro coupé ou non par un admin (F108, F109).
    pub server_mute: ServerMute,
    /// Micro et casque choisis par l'utilisateur (F140).
    pub self_voice: SelfVoice,
}

/// Nombre de messages non lus d'un canal pour l'utilisateur connecté (F35).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreadCount {
    /// Canal concerné.
    pub channel_id: ChannelId,
    /// Nombre de messages postérieurs au dernier message lu.
    pub count: u64,
    /// Parmi eux, ceux qui mentionnent l'utilisateur par `@pseudo`
    /// (F115, F152).
    pub mentions: u64,
    /// Parmi eux, ceux qui portent `@tous` (F116, F152). Un message ne
    /// compte jamais dans les deux.
    pub everyone_mentions: u64,
    /// Parmi eux, ceux qui répondent à un message de l'utilisateur sans le
    /// mentionner (F215). Un message compte dans un seul de `mentions`,
    /// `everyone_mentions` et `replies`, dans cet ordre de priorité.
    pub replies: u64,
}

/// État du serveur envoyé une fois l'authentification réussie.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerSnapshot {
    /// Nom du serveur.
    pub name: ServerName,
    /// Public ou protégé par mot de passe.
    pub access: ServerAccess,
    /// Débit appliqué aux nouveaux canaux vocaux.
    pub default_bitrate: Bitrate,
    /// Catégories, dans l'ordre des positions.
    pub categories: Vec<CategoryInfo>,
    /// Canaux, triés par catégorie puis position.
    pub channels: Vec<ChannelInfo>,
    /// Utilisateurs connectés, y compris soi-même.
    pub users: Vec<OnlineUser>,
    /// Présences dans les canaux vocaux.
    pub voice_states: Vec<VoiceState>,
    /// Non-lus par canal ; un canal absent n'a aucun non-lu.
    pub unread: Vec<UnreadCount>,
    /// Partages d'écran en cours (F120).
    pub shares: Vec<ShareInfo>,
    /// Plafond de débit d'un partage d'écran (F125).
    pub share_max_bitrate: VideoBitrate,
}

/// Message de chat (F30, F31, F33).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    /// Identifiant, croissant dans le temps.
    pub id: MessageId,
    /// Canal du message.
    pub channel_id: ChannelId,
    /// Auteur.
    pub author_id: UserId,
    /// Pseudo de l'auteur au moment de l'affichage.
    pub author_nickname: Nickname,
    /// Texte brut.
    pub body: MessageBody,
    /// Date et heure d'envoi.
    pub created_at: Timestamp,
    /// Date de la dernière modification ; `null` si jamais modifié (F33).
    pub edited_at: Option<Timestamp>,
    /// Mentions résolues par le serveur (F112, F114).
    pub mentions: MentionSet,
    /// Message cité, vu par le destinataire ; `null` : pas une réponse
    /// (F211).
    pub reply: Option<Reply>,
    /// Épinglé ou non (F219).
    pub pin: PinState,
}

/// Reste-t-il des messages de ce côté d'une page (F32, F214) ? En JSON :
/// `"more"` ou `"complete"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryState {
    /// D'autres messages existent de ce côté.
    More,
    /// Le bout du canal est atteint de ce côté.
    Complete,
}

/// L'utilisateur parle-t-il (F25) ? En JSON : `"speaking"` ou `"silent"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeakingState {
    /// La détection de voix du client est active.
    Speaking,
    /// Silence.
    Silent,
}

/// Raison d'une déconnexion décidée par le serveur.
///
/// En JSON : `{"kind":"kicked"}`, `{"kind":"banned","expiry":{…}}`,
/// `{"kind":"session_replaced"}` ou `{"kind":"server_shutdown"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DisconnectReason {
    /// Expulsé par un admin.
    Kicked,
    /// Banni par un admin (F41).
    Banned {
        /// Fin du bannissement.
        expiry: BanExpiry,
    },
    /// La même identité s'est connectée depuis une autre session.
    SessionReplaced,
    /// Le serveur s'arrête.
    ServerShutdown,
}
