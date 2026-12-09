//! Noms des champs et des valeurs du fichier version 2 : une seule source
//! pour l'analyse, le rendu et la retouche.

use disvoice_protocol::{
    ChannelAudience, ChannelFormatting, ChannelType, HistoryMode, SharePolicy,
};

pub(crate) const CONFIG_VERSION: &str = "config_version";
pub(crate) const NAME: &str = "name";
pub(crate) const MAX_USERS: &str = "max_users";
pub(crate) const DEFAULT_BITRATE: &str = "default_bitrate_kbps";
pub(crate) const SHARE_MAX_BITRATE: &str = "share_max_bitrate_kbps";
pub(crate) const ADMINS: &str = "admins";
pub(crate) const PASSWORD: &str = "password";
pub(crate) const NETWORK: &str = "network";
pub(crate) const BANS: &str = "bans";
pub(crate) const CHANNELS: &str = "channels";
pub(crate) const CATEGORIES: &str = "categories";

pub(crate) const BIND_ADDRESS: &str = "bind_address";
pub(crate) const WEBSOCKET_PORT: &str = "websocket_port";
pub(crate) const AUDIO_PORT: &str = "audio_port";
pub(crate) const PUBLIC_AUDIO_ADDRESS: &str = "public_audio_address";

pub(crate) const PUBLIC_KEY: &str = "public_key";
pub(crate) const EXPIRES: &str = "expires";

pub(crate) const ID: &str = "id";
pub(crate) const TYPE: &str = "type";
pub(crate) const BITRATE: &str = "bitrate_kbps";
pub(crate) const HISTORY: &str = "history";
pub(crate) const AUDIENCE: &str = "audience";
pub(crate) const SHARE: &str = "share";
pub(crate) const FORMATTING: &str = "formatting";

/// Champs admis à la racine (`password` est traité à part).
pub(crate) const ROOT_KEYS: &[&str] = &[
    CONFIG_VERSION,
    NAME,
    MAX_USERS,
    DEFAULT_BITRATE,
    SHARE_MAX_BITRATE,
    ADMINS,
    NETWORK,
    BANS,
    CHANNELS,
    CATEGORIES,
];
/// Champs admis dans `[network]`.
pub(crate) const NETWORK_KEYS: &[&str] = &[
    BIND_ADDRESS,
    WEBSOCKET_PORT,
    AUDIO_PORT,
    PUBLIC_AUDIO_ADDRESS,
];
/// Champs admis dans un bloc `[[bans]]`.
pub(crate) const BAN_KEYS: &[&str] = &[PUBLIC_KEY, EXPIRES];
/// Champs admis dans un bloc de canal.
pub(crate) const CHANNEL_KEYS: &[&str] = &[
    ID, NAME, TYPE, BITRATE, HISTORY, AUDIENCE, SHARE, FORMATTING,
];
/// Champs admis dans un bloc `[[categories]]`.
pub(crate) const CATEGORY_KEYS: &[&str] = &[ID, NAME, CHANNELS];

/// Mot du fichier pour un type de canal.
pub(crate) fn channel_type_word(channel_type: ChannelType) -> &'static str {
    match channel_type {
        ChannelType::Voice => "voice",
        ChannelType::Text => "text",
    }
}

/// Type de canal d'après son mot.
pub(crate) fn channel_type_from(word: &str) -> Option<ChannelType> {
    find_word(
        [ChannelType::Voice, ChannelType::Text],
        channel_type_word,
        word,
    )
}

/// Mot du fichier pour un réglage d'historique.
pub(crate) fn history_word(history: HistoryMode) -> &'static str {
    match history {
        HistoryMode::Full => "full",
        HistoryMode::SinceJoin => "since_join",
    }
}

/// Réglage d'historique d'après son mot.
pub(crate) fn history_from(word: &str) -> Option<HistoryMode> {
    find_word(
        [HistoryMode::Full, HistoryMode::SinceJoin],
        history_word,
        word,
    )
}

/// Mot du fichier pour l'accès à un canal.
pub(crate) fn audience_word(audience: ChannelAudience) -> &'static str {
    match audience {
        ChannelAudience::Everyone => "everyone",
        ChannelAudience::Admins => "admins",
    }
}

/// Accès à un canal d'après son mot.
pub(crate) fn audience_from(word: &str) -> Option<ChannelAudience> {
    find_word(
        [ChannelAudience::Everyone, ChannelAudience::Admins],
        audience_word,
        word,
    )
}

/// Mot du fichier pour le droit de partager d'un canal vocal.
pub(crate) fn share_word(share: SharePolicy) -> &'static str {
    match share {
        SharePolicy::Everyone => "everyone",
        SharePolicy::Admins => "admins",
        SharePolicy::Nobody => "nobody",
    }
}

/// Droit de partager d'après son mot.
pub(crate) fn share_from(word: &str) -> Option<SharePolicy> {
    find_word(
        [
            SharePolicy::Everyone,
            SharePolicy::Admins,
            SharePolicy::Nobody,
        ],
        share_word,
        word,
    )
}

/// Mot du fichier pour la mise en forme d'un canal (F199).
pub(crate) fn formatting_word(formatting: ChannelFormatting) -> &'static str {
    match formatting {
        ChannelFormatting::Enabled => "enabled",
        ChannelFormatting::Disabled => "disabled",
    }
}

/// Mise en forme d'après son mot.
pub(crate) fn formatting_from(word: &str) -> Option<ChannelFormatting> {
    find_word(
        [ChannelFormatting::Enabled, ChannelFormatting::Disabled],
        formatting_word,
        word,
    )
}

/// Valeur dont le mot est `word`, parmi toutes les valeurs du type.
fn find_word<T: Copy, const N: usize>(
    all: [T; N],
    word_of: fn(T) -> &'static str,
    word: &str,
) -> Option<T> {
    all.into_iter().find(|value| word_of(*value) == word)
}
