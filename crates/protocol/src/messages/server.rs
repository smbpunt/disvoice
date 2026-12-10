//! Messages envoyés par le serveur.

use serde::{Deserialize, Serialize};

use crate::error::ErrorCode;
use crate::types::binary::{Challenge, ConfigRevision};
use crate::types::chat::{MessageReaction, ReactionChange, ReactionCount, Reactor};
use crate::types::config::{ConfigChange, ConfigText};
use crate::types::emoji::Emoji;
use crate::types::ids::{ChannelId, MessageId, UserId};
use crate::types::model::{
    CategoryInfo, ChannelInfo, ChatMessage, DisconnectReason, HistoryState, OnlineUser, Role,
    ServerAccess, ServerSnapshot, SpeakingState,
};
use crate::types::share::{ShareInfo, ShareStopReason, VideoBitrate};
use crate::types::text::{IceCandidateLine, MediaId, ServerName, SessionDescription};
use crate::types::values::{Bitrate, RequestId};
use crate::types::voice::{MediaSession, SelfVoice, ServerMute, VoiceJoinReason, VoiceLeaveReason};

/// Message du serveur vers le client, typé par le champ `type`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    // --- Connexion ---
    /// Premier message après l'ouverture du WebSocket : le défi à signer.
    Hello {
        /// Version de protocole du serveur.
        protocol_version: u32,
        /// Nom du serveur.
        server_name: ServerName,
        /// Public ou protégé par mot de passe.
        access: ServerAccess,
        /// Défi aléatoire, propre à cette connexion.
        challenge: Challenge,
    },
    /// Authentification réussie : identité, rôle et état complet du serveur.
    Welcome {
        /// Identifiant attribué à l'identité.
        user_id: UserId,
        /// Rôle de l'utilisateur.
        role: Role,
        /// État du serveur.
        server: ServerSnapshot,
    },
    /// Requête réussie. Envoyé pour toute requête acceptée après `welcome` ;
    /// les événements qu'elle provoque peuvent arriver avant ou après.
    Ack {
        /// Requête acceptée.
        request_id: RequestId,
    },
    /// Erreur, en réponse à une requête ou spontanée (`request_id` nul).
    Error {
        /// Requête en cause, si l'erreur y répond.
        request_id: Option<RequestId>,
        /// Nature de l'erreur.
        error: ErrorCode,
    },
    /// Le serveur va fermer la connexion.
    Disconnected {
        /// Raison de la fermeture.
        reason: DisconnectReason,
    },

    // --- Utilisateurs et serveur ---
    /// Un utilisateur vient de se connecter.
    UserConnected {
        /// Utilisateur connecté.
        user: OnlineUser,
    },
    /// Un utilisateur s'est déconnecté.
    UserDisconnected {
        /// Utilisateur parti.
        user_id: UserId,
    },
    /// Le rôle d'un utilisateur a changé (promotion, rétrogradation, jeton admin).
    RoleChanged {
        /// Utilisateur concerné.
        user_id: UserId,
        /// Nouveau rôle.
        role: Role,
    },
    /// Le serveur a été renommé.
    ServerRenamed {
        /// Nouveau nom.
        name: ServerName,
    },
    /// Le serveur est devenu public ou protégé.
    ServerAccessChanged {
        /// Nouvel accès.
        access: ServerAccess,
    },
    /// Le débit par défaut des nouveaux canaux vocaux a changé.
    DefaultBitrateChanged {
        /// Nouveau débit par défaut.
        bitrate: Bitrate,
    },
    /// Ce que la session a le droit de voir a changé (rôle, canal rendu à
    /// tous) : état complet qui remplace l'état local, non-lus compris.
    ViewRefreshed {
        /// État du serveur vu par la session.
        server: ServerSnapshot,
    },

    // --- Catégories et canaux ---
    /// Nouvelle disposition complète des catégories et canaux, envoyée après
    /// toute création, modification, déplacement ou suppression.
    LayoutChanged {
        /// Catégories, dans l'ordre des positions.
        categories: Vec<CategoryInfo>,
        /// Canaux, triés par catégorie puis position.
        channels: Vec<ChannelInfo>,
    },

    // --- Vocal ---
    /// Un utilisateur a rejoint un canal vocal (F12), envoyé à ceux qui
    /// voient le canal.
    VoiceJoined {
        /// Utilisateur.
        user_id: UserId,
        /// Canal rejoint.
        channel_id: ChannelId,
        /// Micro coupé ou non par un admin (F109).
        server_mute: ServerMute,
        /// Micro et casque choisis par l'utilisateur (F140).
        self_voice: SelfVoice,
        /// Arrivée volontaire ou déplacement par un admin (F136).
        reason: VoiceJoinReason,
    },
    /// Un utilisateur a quitté un canal vocal (F12), envoyé à ceux qui
    /// voient le canal.
    VoiceLeft {
        /// Utilisateur.
        user_id: UserId,
        /// Canal quitté.
        channel_id: ChannelId,
        /// Raison de la sortie (F136).
        reason: VoiceLeaveReason,
    },
    /// Un utilisateur en vocal a changé son état micro/casque (F140),
    /// envoyé à ceux qui voient le canal.
    SelfVoiceChanged {
        /// Utilisateur.
        user_id: UserId,
        /// Canal vocal où il est.
        channel_id: ChannelId,
        /// Nouvel état.
        state: SelfVoice,
    },
    /// Offre SDP du serveur (renégociation après ajout ou retrait de pistes).
    SdpOffer {
        /// Session visée.
        session: MediaSession,
        /// Description de session.
        sdp: SessionDescription,
    },
    /// Réponse SDP du serveur à l'offre du client.
    SdpAnswer {
        /// Session visée.
        session: MediaSession,
        /// Description de session.
        sdp: SessionDescription,
    },
    /// Candidat ICE du serveur.
    IceCandidate {
        /// Session visée.
        session: MediaSession,
        /// Ligne de candidat.
        candidate: IceCandidateLine,
    },
    /// La piste audio `mid` transporte la voix de cet utilisateur.
    VoiceTrack {
        /// Utilisateur émetteur.
        user_id: UserId,
        /// Identifiant de média de la piste dans la session WebRTC.
        mid: MediaId,
    },
    /// Un utilisateur commence ou arrête de parler (F25), envoyé à tous.
    SpeakingChanged {
        /// Utilisateur.
        user_id: UserId,
        /// Canal vocal où il parle.
        channel_id: ChannelId,
        /// Nouvel état.
        state: SpeakingState,
    },

    // --- Modération vocale (F108 à F111) ---
    /// Le micro d'un utilisateur a été coupé ou rétabli par un admin,
    /// envoyé à tous (cible comprise).
    ServerMuteChanged {
        /// Utilisateur concerné.
        user_id: UserId,
        /// Coupé ou rétabli.
        state: ServerMute,
    },
    /// Un admin vient de déplacer la session vers ce canal vocal : sa
    /// session WebRTC vocale est fermée, à rouvrir par `sdp_offer`.
    VoiceMoved {
        /// Canal vocal de destination.
        channel_id: ChannelId,
    },

    // --- Partage d'écran (F117 à F125) ---
    /// Un partage commence, envoyé à ceux qui voient le canal.
    ShareStarted {
        /// Partage annoncé.
        share: ShareInfo,
    },
    /// Un partage s'arrête, envoyé à ceux qui voient le canal.
    ShareStopped {
        /// Partageur.
        user_id: UserId,
        /// Canal vocal du partage.
        channel_id: ChannelId,
        /// Raison de l'arrêt.
        reason: ShareStopReason,
    },
    /// Le plafond de débit d'un partage a changé, envoyé à tous.
    ShareBitrateChanged {
        /// Nouveau plafond.
        max_bitrate: VideoBitrate,
    },

    // --- Chat ---
    /// Nouveau message (F35), envoyé à tous, auteur compris.
    MessageCreated {
        /// Message créé.
        message: ChatMessage,
    },
    /// Message modifié (F33), envoyé à tous.
    MessageEdited {
        /// Message dans sa nouvelle version.
        message: ChatMessage,
    },
    /// Message supprimé (F33, F34), envoyé à tous.
    MessageDeleted {
        /// Canal du message.
        channel_id: ChannelId,
        /// Message supprimé.
        message_id: MessageId,
    },
    /// Page d'historique en réponse à `fetch_history` (F32, F214), au seul
    /// demandeur.
    History {
        /// Canal concerné.
        channel_id: ChannelId,
        /// Au plus 50 messages, du plus récent au plus ancien, et moins si
        /// la trame dépasserait `MAX_PAGE_BYTES`.
        messages: Vec<ChatMessage>,
        /// Reste-t-il des messages plus anciens ?
        older: HistoryState,
        /// Reste-t-il des messages plus récents ?
        newer: HistoryState,
        /// Réactions des messages de la page, vues par le demandeur ; pour
        /// un message, par la plus ancienne réaction encore présente.
        reactions: Vec<MessageReaction>,
    },
    /// Une réaction a été ajoutée ou retirée (F206), envoyé à ceux qui
    /// peuvent lire le message.
    ReactionChanged {
        /// Canal du message.
        channel_id: ChannelId,
        /// Message.
        message_id: MessageId,
        /// Emoji.
        emoji: Emoji,
        /// Qui a réagi ou retiré sa réaction.
        user_id: UserId,
        /// Ajout ou retrait.
        change: ReactionChange,
        /// Nouveau nombre ; 0 : la pastille disparaît.
        count: ReactionCount,
    },
    /// Un admin a retiré cet emoji du message, pour tous (F210).
    ReactionCleared {
        /// Canal du message.
        channel_id: ChannelId,
        /// Message.
        message_id: MessageId,
        /// Emoji retiré.
        emoji: Emoji,
    },
    /// Qui a réagi, en réponse à `fetch_reactors` (F208), juste après son
    /// `ack`.
    Reactors {
        /// Message.
        message_id: MessageId,
        /// Emoji.
        emoji: Emoji,
        /// Les 50 premiers à avoir réagi au plus.
        users: Vec<Reactor>,
        /// Nombre total de personnes.
        total: ReactionCount,
    },
    /// Un message a été épinglé (F219), envoyé à ceux qui peuvent le lire.
    MessagePinned {
        /// Canal du message.
        channel_id: ChannelId,
        /// Message.
        message_id: MessageId,
    },
    /// Un message a été désépinglé, envoyé à ceux qui peuvent le lire.
    MessageUnpinned {
        /// Canal du message.
        channel_id: ChannelId,
        /// Message.
        message_id: MessageId,
    },
    /// Page de messages épinglés, en réponse à `fetch_pins` (F218), juste
    /// après son `ack`.
    Pins {
        /// Canal concerné.
        channel_id: ChannelId,
        /// Épinglés lisibles, du plus récent au plus ancien.
        messages: Vec<ChatMessage>,
        /// Reste-t-il des épinglés plus anciens ?
        state: HistoryState,
    },
    /// Résultats d'une recherche, en réponse à `search_messages` (F222),
    /// juste après son `ack`.
    SearchResults {
        /// Au plus 25 messages, du plus récent au plus ancien.
        messages: Vec<ChatMessage>,
        /// Reste-t-il des résultats plus anciens ?
        state: HistoryState,
    },

    // --- Configuration (au seul demandeur) ---
    /// Configuration courante, en réponse à `get_config` (F87).
    Config {
        /// Même TOML que le fichier du serveur.
        toml: ConfigText,
        /// Révision de l'état décrit.
        revision: ConfigRevision,
    },
    /// Plan d'un TOML, en réponse à `plan_config` ; rien n'est modifié (F88).
    ConfigPlan {
        /// Révision courante, sur laquelle porte le plan.
        revision: ConfigRevision,
        /// Changements, dans l'ordre d'application.
        changes: Vec<ConfigChange>,
    },
    /// Configuration appliquée, en réponse à `apply_config` (F89).
    ConfigApplied {
        /// Nouvelle révision.
        revision: ConfigRevision,
        /// Changements appliqués.
        changes: Vec<ConfigChange>,
    },
}
