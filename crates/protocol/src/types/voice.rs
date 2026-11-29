//! Vocal V1.2 : sessions WebRTC d'un participant et coupure du micro par
//! un admin (F108).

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
