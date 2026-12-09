//! Constantes partagées entre le client et le serveur.

/// Version du protocole. Le client l'annonce dans `auth` ; le serveur refuse
/// une version différente de la sienne.
pub const PROTOCOL_VERSION: u32 = 5;

/// Port TCP par défaut du WebSocket TLS (signalisation et chat).
pub const DEFAULT_WEBSOCKET_PORT: u16 = 7443;

/// Port UDP par défaut du transport audio (WebRTC).
pub const DEFAULT_AUDIO_PORT: u16 = 7444;

/// Taille maximale d'une trame WebSocket, en octets. Au-delà, la connexion
/// est fermée.
pub const MAX_FRAME_BYTES: usize = 64 * 1024;

/// Nombre de messages par page d'historique (F32).
pub const HISTORY_PAGE_SIZE: usize = 50;

/// Taille maximale d'une page (`history`, `pins`, `search_results`) une
/// fois en JSON, en octets : la page s'arrête avant de la dépasser, avec
/// toujours au moins un message (F32).
pub const MAX_PAGE_BYTES: usize = 48 * 1024;

/// Nombre d'emojis différents au plus sous un message (F209).
pub const MAX_REACTION_EMOJIS: usize = 5;

/// Nombre de personnes au plus rendues par `reactors` (F208).
pub const MAX_REACTORS: usize = 50;

/// Nombre de messages épinglés au plus par canal (F217).
pub const MAX_PINS_PER_CHANNEL: usize = 50;

/// Nombre de résultats par page de recherche (F222).
pub const SEARCH_PAGE_SIZE: usize = 25;

/// Longueur maximale d'une recherche, en caractères (F221).
pub const MAX_SEARCH_CHARS: usize = 100;

/// Longueur maximale d'un message de chat, en caractères (F30).
pub const MAX_MESSAGE_CHARS: usize = 2000;

/// Longueur minimale d'un pseudo, en caractères.
pub const MIN_NICKNAME_CHARS: usize = 2;

/// Longueur maximale d'un pseudo, en caractères.
pub const MAX_NICKNAME_CHARS: usize = 32;

/// Longueur maximale d'un nom de canal, de catégorie ou de serveur.
pub const MAX_NAME_CHARS: usize = 64;

/// Longueur maximale du mot de passe serveur, en caractères.
pub const MAX_PASSWORD_CHARS: usize = 128;

/// Longueur maximale d'une description de session SDP, en caractères.
/// Le relais ajoute une piste audio par autre membre du canal (environ
/// 950 caractères chacune) : 48 Kio couvrent 50 participants dans un même
/// canal, tout en tenant dans une trame WebSocket une fois en JSON.
pub const MAX_SDP_CHARS: usize = 48 * 1024;

/// Longueur maximale d'une ligne de candidat ICE, en caractères.
pub const MAX_ICE_CANDIDATE_CHARS: usize = 1024;

/// Longueur maximale d'un identifiant de média WebRTC (`mid`).
pub const MAX_MEDIA_ID_CHARS: usize = 32;

/// Débit audio minimal d'un canal vocal, en kbit/s (F26).
pub const MIN_BITRATE_KBPS: u32 = 32;

/// Débit audio maximal d'un canal vocal, en kbit/s (F26).
pub const MAX_BITRATE_KBPS: u32 = 128;

/// Débit audio par défaut d'un canal vocal, en kbit/s (F26).
pub const DEFAULT_BITRATE_KBPS: u32 = 64;

/// Débit minimal d'un partage d'écran, en kbit/s (F125).
pub const MIN_VIDEO_BITRATE_KBPS: u32 = 1_000;

/// Débit maximal d'un partage d'écran que le plafond du serveur peut
/// autoriser, en kbit/s (F125).
pub const MAX_VIDEO_BITRATE_KBPS: u32 = 20_000;

/// Plafond par défaut du débit d'un partage d'écran, en kbit/s (F125).
pub const DEFAULT_VIDEO_BITRATE_KBPS: u32 = 8_000;

/// Nombre maximal de partages d'écran en même temps dans un canal (F118).
pub const MAX_SHARES_PER_CHANNEL: usize = 3;

/// Nombre maximal d'utilisateurs mentionnés par un message (F112) : au-delà,
/// les pseudos suivants restent du texte.
pub const MAX_MENTIONS: usize = 50;

/// Mot qui mentionne tous les lecteurs d'un canal, après `@` (F114).
pub const EVERYONE_MENTION: &str = "tous";

/// Durée maximale d'un bannissement temporaire, en secondes (10 ans).
/// Au-delà, il faut un bannissement définitif.
pub const MAX_BAN_SECONDS: u64 = 10 * 365 * 24 * 3600;

/// Taille maximale d'une configuration TOML échangée par le protocole, en
/// octets : elle tient dans une trame WebSocket, échappement JSON compris.
pub const MAX_CONFIG_BYTES: usize = 32 * 1024;

/// Longueur maximale du résumé en clair d'un changement de configuration,
/// en caractères.
pub const MAX_CHANGE_SUMMARY_CHARS: usize = 512;

/// Taille du défi d'authentification envoyé par le serveur, en octets.
pub const CHALLENGE_BYTES: usize = 32;

/// Taille du jeton admin du premier démarrage, en octets (F42).
pub const ADMIN_TOKEN_BYTES: usize = 16;

/// Type de charge RTP de la vidéo d'un partage d'écran dans la session
/// `screen` : H.264 (`H264/90000`, `packetization-mode=1`), seul accepté
/// par le serveur (F117).
pub const H264_PAYLOAD_TYPE: u8 = 108;

/// Type de charge RTP du renvoi (RTX) de la vidéo H.264.
pub const H264_RTX_PAYLOAD_TYPE: u8 = 109;

/// `profile-level-id` de la vidéo H.264 : Constrained Baseline, niveau 3.1
/// (`42e01f`), donc sans images B.
pub const H264_PROFILE_LEVEL_ID: u32 = 0x42_e0_1f;
