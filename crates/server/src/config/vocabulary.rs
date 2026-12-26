//! Names of the fields and values of the version 2 file: a single source
//! for parsing, rendering and patching.

use disvoice_protocol::{
    ChannelAudience, ChannelFormatting, ChannelType, FilePolicy, GifLibraryState, HistoryMode,
    PlaybackPolicy, Retention, SharePolicy, VideoDefinition,
};

pub(crate) const CONFIG_VERSION: &str = "config_version";
pub(crate) const NAME: &str = "name";
pub(crate) const SERVER_PHOTO: &str = "server_photo";
pub(crate) const MAX_USERS: &str = "max_users";
pub(crate) const DEFAULT_BITRATE: &str = "default_bitrate_kbps";
pub(crate) const SHARE_MAX_DEFINITION: &str = "share_max_definition";
pub(crate) const SHARE_MAX_FRAME_RATE: &str = "share_max_frame_rate";
pub(crate) const SHARE_MAX_BITRATE: &str = "share_max_bitrate_kbps";
pub(crate) const WEBCAMS_PER_CHANNEL: &str = "webcams_per_channel";
pub(crate) const WEBCAM_MAX_DEFINITION: &str = "webcam_max_definition";
pub(crate) const WEBCAM_MAX_BITRATE: &str = "webcam_max_bitrate_kbps";
pub(crate) const PRIORITY_ATTENUATION: &str = "priority_attenuation_percent";
pub(crate) const ADMINS: &str = "admins";
pub(crate) const PASSWORD: &str = "password";
pub(crate) const NETWORK: &str = "network";
pub(crate) const BANS: &str = "bans";
pub(crate) const CHANNELS: &str = "channels";
pub(crate) const CATEGORIES: &str = "categories";
pub(crate) const STORAGE: &str = "storage";
pub(crate) const PROFILE: &str = "profile";
pub(crate) const DIRECT_MESSAGES: &str = "direct_messages";
pub(crate) const LINK_PREVIEWS: &str = "link_previews";
/// Section of the music and videos, and right to launch them in a channel.
pub(crate) const PLAYBACK: &str = "playback";

pub(crate) const MAX_FILE_MB: &str = "max_file_mb";
pub(crate) const TOTAL_QUOTA_MB: &str = "total_quota_mb";
pub(crate) const MEMBER_QUOTA_MB: &str = "member_quota_mb";
pub(crate) const ALERT_PERCENT: &str = "alert_percent";
pub(crate) const GIF_LIBRARY: &str = "gif_library";

pub(crate) const PHOTOS: &str = "photos";
pub(crate) const LINKS: &str = "links";
pub(crate) const TAGLINES: &str = "taglines";

pub(crate) const ENABLED: &str = "enabled";
pub(crate) const GROUPS: &str = "groups";
pub(crate) const KEEP: &str = "keep";
pub(crate) const ALLOWED_DOMAINS: &str = "allowed_domains";
pub(crate) const BLOCKED_DOMAINS: &str = "blocked_domains";
pub(crate) const COMPANION_KEY: &str = "companion_key";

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
pub(crate) const WEBCAM: &str = "webcam";
pub(crate) const FORMATTING: &str = "formatting";
pub(crate) const FILES: &str = "files";
pub(crate) const KEEP_FILES: &str = "keep_files";
pub(crate) const KEEP_MESSAGES: &str = "keep_messages";
/// Retention without limit; the others are a number of days.
pub(crate) const FOREVER: &str = "forever";

/// Fields allowed at the root (`password` is handled separately).
pub(crate) const ROOT_KEYS: &[&str] = &[
    CONFIG_VERSION,
    NAME,
    SERVER_PHOTO,
    MAX_USERS,
    DEFAULT_BITRATE,
    SHARE_MAX_DEFINITION,
    SHARE_MAX_FRAME_RATE,
    SHARE_MAX_BITRATE,
    WEBCAMS_PER_CHANNEL,
    WEBCAM_MAX_DEFINITION,
    WEBCAM_MAX_BITRATE,
    PRIORITY_ATTENUATION,
    ADMINS,
    NETWORK,
    STORAGE,
    PROFILE,
    DIRECT_MESSAGES,
    LINK_PREVIEWS,
    PLAYBACK,
    BANS,
    CHANNELS,
    CATEGORIES,
];
/// Fields allowed in `[network]`.
pub(crate) const NETWORK_KEYS: &[&str] = &[
    BIND_ADDRESS,
    WEBSOCKET_PORT,
    AUDIO_PORT,
    PUBLIC_AUDIO_ADDRESS,
];
/// Fields allowed in `[storage]`.
pub(crate) const STORAGE_KEYS: &[&str] = &[
    MAX_FILE_MB,
    TOTAL_QUOTA_MB,
    MEMBER_QUOTA_MB,
    ALERT_PERCENT,
    GIF_LIBRARY,
];
/// Fields allowed in `[profile]` (F312).
pub(crate) const PROFILE_KEYS: &[&str] = &[PHOTOS, LINKS, TAGLINES];
/// Fields allowed in `[direct_messages]` (F367).
pub(crate) const DIRECT_MESSAGES_KEYS: &[&str] = &[ENABLED, GROUPS, KEEP];
/// Fields allowed in `[link_previews]` (F398, F399).
pub(crate) const LINK_PREVIEWS_KEYS: &[&str] = &[ENABLED, ALLOWED_DOMAINS, BLOCKED_DOMAINS];
/// Fields allowed in `[playback]` (F542, F545).
pub(crate) const PLAYBACK_KEYS: &[&str] = &[ENABLED, COMPANION_KEY];
/// Fields allowed in a `[[bans]]` block.
pub(crate) const BAN_KEYS: &[&str] = &[PUBLIC_KEY, EXPIRES];
/// Fields allowed in a channel block.
pub(crate) const CHANNEL_KEYS: &[&str] = &[
    ID,
    NAME,
    TYPE,
    BITRATE,
    HISTORY,
    AUDIENCE,
    SHARE,
    WEBCAM,
    PLAYBACK,
    FORMATTING,
    FILES,
    KEEP_FILES,
    KEEP_MESSAGES,
];
/// Fields allowed in a `[[categories]]` block.
pub(crate) const CATEGORY_KEYS: &[&str] = &[ID, NAME, CHANNELS];

/// Word of the file for a channel type.
pub(crate) fn channel_type_word(channel_type: ChannelType) -> &'static str {
    match channel_type {
        ChannelType::Voice => "voice",
        ChannelType::Text => "text",
    }
}

/// Channel type from its word.
pub(crate) fn channel_type_from(word: &str) -> Option<ChannelType> {
    find_word(
        [ChannelType::Voice, ChannelType::Text],
        channel_type_word,
        word,
    )
}

/// Word of the file for a history setting.
pub(crate) fn history_word(history: HistoryMode) -> &'static str {
    match history {
        HistoryMode::Full => "full",
        HistoryMode::SinceJoin => "since_join",
    }
}

/// History setting from its word.
pub(crate) fn history_from(word: &str) -> Option<HistoryMode> {
    find_word(
        [HistoryMode::Full, HistoryMode::SinceJoin],
        history_word,
        word,
    )
}

/// Word of the file for the access to a channel.
pub(crate) fn audience_word(audience: ChannelAudience) -> &'static str {
    match audience {
        ChannelAudience::Everyone => "everyone",
        ChannelAudience::Admins => "admins",
    }
}

/// Access to a channel from its word.
pub(crate) fn audience_from(word: &str) -> Option<ChannelAudience> {
    find_word(
        [ChannelAudience::Everyone, ChannelAudience::Admins],
        audience_word,
        word,
    )
}

/// Word of the file for the right to share, or to send a webcam, of a voice
/// channel.
pub(crate) fn share_word(share: SharePolicy) -> &'static str {
    match share {
        SharePolicy::Everyone => "everyone",
        SharePolicy::Admins => "admins",
        SharePolicy::Nobody => "nobody",
    }
}

/// Right to share or to send a webcam from its word.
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

/// Word of the file for the right to launch music or a video in a voice
/// channel (F541).
pub(crate) fn playback_word(playback: PlaybackPolicy) -> &'static str {
    match playback {
        PlaybackPolicy::Everyone => "everyone",
        PlaybackPolicy::Admins => "admins",
        PlaybackPolicy::Nobody => "nobody",
    }
}

/// Right to launch music or a video from its word.
pub(crate) fn playback_from(word: &str) -> Option<PlaybackPolicy> {
    find_word(
        [
            PlaybackPolicy::Everyone,
            PlaybackPolicy::Admins,
            PlaybackPolicy::Nobody,
        ],
        playback_word,
        word,
    )
}

/// Word of the file for the definition of a video (F472, F473).
pub(crate) fn definition_word(definition: VideoDefinition) -> &'static str {
    match definition {
        VideoDefinition::P480 => "480p",
        VideoDefinition::P720 => "720p",
        VideoDefinition::P1080 => "1080p",
        VideoDefinition::P1440 => "1440p",
    }
}

/// Definition of a video from its word.
pub(crate) fn definition_from(word: &str) -> Option<VideoDefinition> {
    find_word(
        [
            VideoDefinition::P480,
            VideoDefinition::P720,
            VideoDefinition::P1080,
            VideoDefinition::P1440,
        ],
        definition_word,
        word,
    )
}

/// Word of the file for the formatting of a channel (F199).
pub(crate) fn formatting_word(formatting: ChannelFormatting) -> &'static str {
    match formatting {
        ChannelFormatting::Enabled => "enabled",
        ChannelFormatting::Disabled => "disabled",
    }
}

/// Formatting from its word.
pub(crate) fn formatting_from(word: &str) -> Option<ChannelFormatting> {
    find_word(
        [ChannelFormatting::Enabled, ChannelFormatting::Disabled],
        formatting_word,
        word,
    )
}

/// Word of the file for who sends files in a channel (F236).
pub(crate) fn files_word(files: FilePolicy) -> &'static str {
    match files {
        FilePolicy::Everyone => "everyone",
        FilePolicy::Admins => "admins",
        FilePolicy::Nobody => "nobody",
    }
}

/// File setting from its word.
pub(crate) fn files_from(word: &str) -> Option<FilePolicy> {
    find_word(
        [FilePolicy::Everyone, FilePolicy::Admins, FilePolicy::Nobody],
        files_word,
        word,
    )
}

/// Word of the file for the state of the GIF library (F252).
pub(crate) fn gif_library_word(state: GifLibraryState) -> &'static str {
    match state {
        GifLibraryState::Enabled => "enabled",
        GifLibraryState::Disabled => "disabled",
    }
}

/// State of the GIF library from its word.
pub(crate) fn gif_library_from(word: &str) -> Option<GifLibraryState> {
    find_word(
        [GifLibraryState::Enabled, GifLibraryState::Disabled],
        gif_library_word,
        word,
    )
}

pub(crate) use crate::cleanup::retention_days;

/// Retention of a number of days written in the file.
pub(crate) fn retention_from_days(days: i64) -> Option<Retention> {
    [
        Retention::Days7,
        Retention::Days30,
        Retention::Days90,
        Retention::Days365,
    ]
    .into_iter()
    .find(|retention| retention_days(*retention) == Some(days))
}

/// Value whose word is `word`, among all the values of the type.
fn find_word<T: Copy, const N: usize>(
    all: [T; N],
    word_of: fn(T) -> &'static str,
    word: &str,
) -> Option<T> {
    all.into_iter().find(|value| word_of(*value) == word)
}
