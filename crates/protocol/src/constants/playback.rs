//! Constants of the music and YouTube videos of a voice channel (V1.14).

/// Length of the identifier of a YouTube video, in characters.
pub const VIDEO_ID_CHARS: usize = 11;

/// Maximum length of the identifier of a YouTube playlist, in characters.
pub const MAX_PLAYLIST_ID_CHARS: usize = 64;

/// Maximum number of entries of a channel, the current one included (F519).
pub const MAX_PLAYBACK_QUEUE: usize = 50;

/// Longest video, in milliseconds (12 h, F519): upper bound of every
/// duration and position.
pub const MAX_PLAYBACK_MS: u64 = 12 * 3600 * 1000;

/// Longest piece of music, in milliseconds (6 h, F519).
pub const MAX_MUSIC_MS: u64 = 6 * 3600 * 1000;

/// Largest common volume, in percent (F526); also the initial one.
pub const MAX_PLAYBACK_VOLUME: u64 = 100;

/// Maximum length of a search by title, in characters (F517).
pub const MAX_PLAYBACK_SEARCH_CHARS: usize = 100;

/// Maximum number of results of a search by title (F517).
pub const PLAYBACK_SEARCH_RESULTS: usize = 5;

/// Path of the WebSocket of the music program, on the TCP port of the
/// server (F545).
pub const COMPANION_PATH: &str = "/music";

/// Maximum length of a version announced by the music program, in
/// characters.
pub const MAX_COMPANION_VERSION_CHARS: usize = 64;

/// Maximum length of a title or of a channel name as the music program
/// sends it, in characters: the server cleans it afterwards.
pub const MAX_SOURCE_TEXT_CHARS: usize = 200;

/// Duration of an Opus frame of music, in milliseconds.
pub const MUSIC_FRAME_MS: u64 = 20;

/// Maximum size of an Opus frame of music, in bytes: it fits in one RTP
/// packet.
pub const MAX_MUSIC_FRAME_BYTES: usize = 1_000;

/// Maximum number of frames of a block of music: one second.
pub const MUSIC_BLOCK_FRAMES: usize = 50;

/// Number of frames of the longest piece of music.
pub const MAX_MUSIC_FRAMES: u64 = MAX_MUSIC_MS / MUSIC_FRAME_MS;
