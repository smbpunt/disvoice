//! Vocal : sessions WebRTC d'un participant, coupure du micro par un admin
//! (F108), état micro/casque choisi (F140) et raisons des présences (F136).

use serde::{Deserialize, Serialize};

/// Session WebRTC visée par la signalisation (`sdp_offer`, `sdp_answer`,
/// `ice_candidate`). En JSON : `"voice"` ou `"screen"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaSession {
    /// Session vocale : voix émise et voix des autres participants.
    Voice,
    /// Session « écran » : partages émis et regardés (F117, F120).
    Screen,
}

/// Micro coupé ou non par un admin (F108). En JSON : `"muted"` ou
/// `"unmuted"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerMute {
    /// Le serveur jette la voix de l'utilisateur.
    Muted,
    /// Rien n'est coupé par le serveur ; valeur par défaut.
    #[default]
    Unmuted,
}

/// Micro et casque choisis par l'utilisateur lui-même (F140). En JSON :
/// `"open"`, `"muted"` ou `"deafened"`.
///
/// Ce n'est qu'un affichage : le serveur ne coupe rien. `Deafened` vaut
/// micro et casque coupés ; « casque coupé, micro ouvert » n'existe pas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelfVoice {
    /// Micro et casque ouverts ; valeur par défaut.
    #[default]
    Open,
    /// Micro coupé, casque ouvert.
    Muted,
    /// Micro et casque coupés.
    Deafened,
}

/// Raison d'une arrivée dans un canal vocal (F136). En JSON : `"joined"`
/// ou `"moved"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceJoinReason {
    /// `join_voice` de l'utilisateur.
    Joined,
    /// Déplacé par un admin (`move_voice`).
    Moved,
}

/// Raison d'une sortie d'un canal vocal (F136). En JSON : `"left"`,
/// `"moved"`, `"removed"`, `"kicked"`, `"banned"`, `"restricted"`,
/// `"disconnected"` ou `"deleted"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceLeaveReason {
    /// `leave_voice`, ou `join_voice` vers un autre canal.
    Left,
    /// Déplacé par un admin (`move_voice`).
    Moved,
    /// Sorti du vocal par un admin (`remove_from_voice`).
    Removed,
    /// Expulsé du serveur.
    Kicked,
    /// Banni du serveur.
    Banned,
    /// Accès au canal perdu : canal devenu réservé, admin rétrogradé ou
    /// invité qui perd l'accès.
    Restricted,
    /// Connexion perdue ou remplacée, serveur arrêté.
    Disconnected,
    /// Canal supprimé.
    Deleted,
}
