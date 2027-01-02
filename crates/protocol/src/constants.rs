//! Constants shared between the client and the server.

mod playback;

pub use playback::*;

/// Protocol version, one more at each change of the protocol: what each side
/// says of itself, in `hello` and in `auth`.
pub const PROTOCOL_VERSION: u32 = 18;

/// Oldest protocol version this one still talks with (F623): see
/// [`is_accepted_version`](crate::is_accepted_version).
pub const OLDEST_PROTOCOL_VERSION: u32 = 18;

/// Default TCP port of the TLS WebSocket (signalling and chat).
pub const DEFAULT_WEBSOCKET_PORT: u16 = 7443;

/// Default UDP port of the audio transport (WebRTC).
pub const DEFAULT_AUDIO_PORT: u16 = 7444;

/// Maximum size of a WebSocket frame, in bytes: everything a client sends,
/// beyond which the server closes the connection, and everything the server
/// sends but its state (see [`MAX_STATE_FRAME_BYTES`]).
pub const MAX_FRAME_BYTES: usize = 64 * 1024;

/// Maximum size, in bytes, of the two frames that carry the whole state of
/// the server, `welcome` and `view_refreshed`. It is what a client accepts to
/// receive, and closes the connection beyond.
pub const MAX_STATE_FRAME_BYTES: usize = 128 * 1024;

/// Number of messages per history page (F32).
pub const HISTORY_PAGE_SIZE: usize = 50;

/// Maximum size of a page (`history`, `pins`, `search_results`) once in
/// JSON, in bytes: the page stops before exceeding it, always with at
/// least one message (F32).
pub const MAX_PAGE_BYTES: usize = 48 * 1024;

/// Maximum number of distinct emojis under a message (F209).
pub const MAX_REACTION_EMOJIS: usize = 5;

/// Maximum number of people returned by `reactors` (F208).
pub const MAX_REACTORS: usize = 50;

/// Maximum number of pinned messages per channel (F217).
pub const MAX_PINS_PER_CHANNEL: usize = 50;

/// Number of results per search page (F222).
pub const SEARCH_PAGE_SIZE: usize = 25;

/// Maximum length of a search, in characters (F221).
pub const MAX_SEARCH_CHARS: usize = 100;

/// Maximum length of a chat message, in characters (F30).
pub const MAX_MESSAGE_CHARS: usize = 2000;

/// Minimum length of a nickname, in characters.
pub const MIN_NICKNAME_CHARS: usize = 2;

/// Maximum length of a nickname, in characters.
pub const MAX_NICKNAME_CHARS: usize = 32;

/// Maximum length of a channel, category, server or group name.
pub const MAX_NAME_CHARS: usize = 64;

/// Maximum length of the server password, in characters.
pub const MAX_PASSWORD_CHARS: usize = 128;

/// Maximum length of an SDP session description, in characters.
/// An offer of the relay has one audio line per other member of the channel,
/// used again by the next after a departure, and one for the music (about 900
/// characters each): 48 KiB covers 50 participants in a single channel, while
/// still fitting in a WebSocket frame once in JSON.
pub const MAX_SDP_CHARS: usize = 48 * 1024;

/// Maximum length of an ICE candidate line, in characters.
pub const MAX_ICE_CANDIDATE_CHARS: usize = 1024;

/// Maximum length of a WebRTC media identifier (`mid`).
pub const MAX_MEDIA_ID_CHARS: usize = 32;

/// Minimum audio bitrate of a voice channel, in kbit/s (F26).
pub const MIN_BITRATE_KBPS: u32 = 32;

/// Maximum audio bitrate of a voice channel, in kbit/s (F26).
pub const MAX_BITRATE_KBPS: u32 = 128;

/// Default audio bitrate of a voice channel, in kbit/s (F26).
pub const DEFAULT_BITRATE_KBPS: u32 = 64;

/// Minimum bitrate of a screen share, in kbit/s (F125).
pub const MIN_VIDEO_BITRATE_KBPS: u32 = 1_000;

/// Maximum screen share bitrate that the server cap can allow, in kbit/s
/// (F125).
pub const MAX_VIDEO_BITRATE_KBPS: u32 = 20_000;

/// Default cap on the bitrate of a screen share, in kbit/s (F125).
pub const DEFAULT_VIDEO_BITRATE_KBPS: u32 = 8_000;

/// Maximum number of simultaneous screen shares in a channel (F118).
pub const MAX_SHARES_PER_CHANNEL: usize = 3;

/// Largest number of webcams an admin can allow in a channel (F470).
pub const MAX_WEBCAMS_PER_CHANNEL: usize = 16;

/// Default maximum number of webcams in a channel (F470).
pub const DEFAULT_WEBCAMS_PER_CHANNEL: usize = 8;

/// Smallest maximum bitrate of a webcam, in kbit/s (F473).
pub const MIN_WEBCAM_BITRATE_KBPS: u32 = 500;

/// Largest maximum bitrate of a webcam, in kbit/s (F473).
pub const MAX_WEBCAM_BITRATE_KBPS: u32 = 6_000;

/// Default maximum bitrate of a webcam, in kbit/s (F473).
pub const DEFAULT_WEBCAM_BITRATE_KBPS: u32 = 3_000;

/// Maximum number of videos a viewer watches at once: all the shares and
/// all the webcams of a channel (F461).
pub const MAX_VIDEO_VIEWS: usize = MAX_SHARES_PER_CHANNEL + MAX_WEBCAMS_PER_CHANNEL;

/// Maximum number of tracks of the `screen` session: the five one sends
/// (two versions and the sound of a share, two versions of a webcam), a
/// picture per view and a sound per share.
pub const MAX_SCREEN_TRACKS: usize = 5 + MAX_VIDEO_VIEWS + MAX_SHARES_PER_CHANNEL;

/// Frames per second of a webcam at most (F471).
pub const WEBCAM_FRAME_RATE: u32 = 30;

/// Width and height of the box of the light version of a share, in pixels
/// (F468).
pub const LIGHT_SHARE_SIZE: (u32, u32) = (960, 540);

/// Maximum bitrate of the light version of a share, in kbit/s: the first key
/// frame of dense text weighs up to 254 KB (T171), and must fit in one second
/// of it.
pub const LIGHT_SHARE_MAX_KBPS: u32 = 2_500;

/// Width and height of the box of the light version of a webcam, in pixels
/// (F468).
pub const LIGHT_WEBCAM_SIZE: (u32, u32) = (640, 360);

/// Maximum bitrate of the light version of a webcam, in kbit/s.
pub const LIGHT_WEBCAM_MAX_KBPS: u32 = 500;

/// Frames per second of every light version (F468).
pub const LIGHT_FRAME_RATE: u32 = 15;

/// Identifier of the RTP header extension that carries the mark of a view
/// (`ViewMark`, one byte): free among those of str0m, and at most 14 to
/// keep the one-byte form of the header.
pub const VIEW_MARK_EXTENSION_ID: u8 = 5;

/// URI of the same extension, in the SDP (`a=extmap`).
pub const VIEW_MARK_EXTENSION_URI: &str = "urn:disvoice:view-mark";

/// Maximum number of users mentioned by a message (F112): beyond it, the
/// following nicknames stay plain text.
pub const MAX_MENTIONS: usize = 50;

/// Word that mentions all readers of a channel, after `@` (F114).
pub const EVERYONE_MENTION: &str = "tous";

/// Maximum duration of a temporary ban, in seconds (10 years).
/// Beyond it, a permanent ban is required.
pub const MAX_BAN_SECONDS: u64 = 10 * 365 * 24 * 3600;

/// Maximum size of a TOML configuration exchanged over the protocol, in
/// bytes: it fits in a WebSocket frame, JSON escaping included.
pub const MAX_CONFIG_BYTES: usize = 32 * 1024;

/// Maximum length of the plain-language summary of a configuration change,
/// in characters.
pub const MAX_CHANGE_SUMMARY_CHARS: usize = 512;

/// Size of the authentication challenge sent by the server, in bytes.
pub const CHALLENGE_BYTES: usize = 32;

/// Size of the first-start admin token, in bytes (F42).
pub const ADMIN_TOKEN_BYTES: usize = 16;

/// RTP payload type of the screen share video in the `screen` session:
/// H.264 (`H264/90000`, `packetization-mode=1`), the only one accepted
/// by the server (F117).
pub const H264_PAYLOAD_TYPE: u8 = 108;

/// RTP payload type of the retransmission (RTX) of the H.264 video.
pub const H264_RTX_PAYLOAD_TYPE: u8 = 109;

/// `profile-level-id` of the H.264 video: Constrained Baseline, level 3.1
/// (`42e01f`), hence without B-frames.
pub const H264_PROFILE_LEVEL_ID: u32 = 0x42_e0_1f;

/// Maximum number of files attached to a message (F234).
pub const MAX_ATTACHMENTS: usize = 5;

/// Largest file the protocol can describe, in bytes (1 GiB): upper bound of
/// a file size and of the maximum size set by an admin (F259).
pub const MAX_FILE_BYTES: u64 = 1024 * 1024 * 1024;

/// Smallest maximum file size an admin can set, in bytes (1 MiB, F259).
pub const MIN_MAX_FILE_BYTES: u64 = 1024 * 1024;

/// Default maximum size of a file, in bytes (10 MiB, F234).
pub const DEFAULT_MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;

/// Maximum size of a thumbnail, in bytes (256 KiB).
pub const MAX_THUMBNAIL_BYTES: u64 = 256 * 1024;

/// Maximum width or height of an image, in pixels.
pub const MAX_PIXEL_SIZE: u64 = 32_767;

/// Maximum length of a file name, in characters.
pub const MAX_FILE_NAME_CHARS: usize = 255;

/// Maximum number of pending uploads per session (F233).
pub const MAX_PENDING_UPLOADS: usize = 10;

/// Delay after which an upload attached to no message is erased, in
/// seconds (F233).
pub const UPLOAD_TTL_SECS: u64 = 600;

/// Size of the file token of a session, in bytes (F230).
pub const FILE_TOKEN_BYTES: usize = 32;

/// Maximum length of a GIF identifier, in characters (F254).
pub const MAX_GIF_ID_CHARS: usize = 128;

/// Maximum length of a GIF page cursor, in characters.
pub const MAX_GIF_CURSOR_CHARS: usize = 256;

/// Number of GIFs per page of `gifs` (F250).
pub const GIF_PAGE_SIZE: usize = 24;

/// Number of files listed in `storage.largest` (F255).
pub const LARGEST_FILES: usize = 20;

/// Maximum number of channels listed in `storage.channels`, the heaviest
/// first.
pub const MAX_STORAGE_CHANNELS: usize = 200;

/// Default share of the total quota or of the disk from which admins are
/// alerted, in percent (F260); admins change it (F267).
pub const DEFAULT_STORAGE_ALERT_PERCENT: u64 = 80;

/// Largest age of a cleanup by age, in days (10 years).
pub const MAX_CLEANUP_DAYS: u64 = 3_650;

/// Maximum length of a tagline, in characters (F293).
pub const MAX_TAGLINE_CHARS: usize = 100;

/// Maximum number of links of a profile (F294).
pub const MAX_PROFILE_LINKS: usize = 5;

/// Maximum length of the handle of a profile link, in characters (F294).
pub const MAX_LINK_HANDLE_CHARS: usize = 64;

/// Maximum size of a profile picture, in bytes (256 KiB, F298).
pub const MAX_AVATAR_BYTES: u64 = 256 * 1024;

/// Maximum side of a profile picture, in pixels (F298): it is square.
pub const MAX_AVATAR_PIXELS: u64 = 256;

/// Maximum length of a profile picture identifier, in characters.
pub const MAX_AVATAR_ID_CHARS: usize = 128;

/// Maximum number of mention spans of a message (F281): beyond it, the
/// rest of the text has no span.
pub const MAX_MENTION_SPANS: usize = 100;

/// Maximum number of participants of a conversation, banned members
/// included (F315).
pub const MAX_CONVERSATION_PARTICIPANTS: usize = 10;

/// Maximum number of groups a member takes part in (F318).
pub const MAX_GROUPS_PER_MEMBER: usize = 100;

/// Number of conversations per page of `conversations` (F323).
pub const CONVERSATION_PAGE_SIZE: usize = 50;

/// Maximum number of conversations with unread messages in the `unread` of
/// `welcome`, the most recently active first (F324).
pub const MAX_UNREAD_CONVERSATIONS: usize = 100;

/// Maximum number of entries of `direct_peers`, the members with whom the
/// session has the most direct messages first (F373).
pub const MAX_DIRECT_PEERS: usize = 200;

/// Maximum number of members a member blocks (F335).
pub const MAX_BLOCKED: usize = 100;

/// Maximum number of members returned by `members` (F321).
pub const MEMBER_SEARCH_SIZE: usize = 25;

/// Maximum length of a member search, in characters (F321).
pub const MAX_MEMBER_QUERY_CHARS: usize = 32;

/// Maximum number of members in `offline_members`, of bans in `bans` (F584).
pub const MEMBER_PAGE_SIZE: usize = 50;

/// Delay after which a "typing" indicator is erased without news, in
/// seconds (F327).
pub const TYPING_TTL_SECS: u64 = 6;

/// Minimum delay between two `typing` of a session, in seconds (F327).
pub const TYPING_INTERVAL_SECS: u64 = 3;

/// Maximum length of the title of a link preview, in characters (F416).
pub const MAX_PREVIEW_TITLE_CHARS: usize = 150;

/// Maximum length of the description of a link preview, in characters
/// (F416).
pub const MAX_PREVIEW_DESCRIPTION_CHARS: usize = 300;

/// Maximum length of the site name or channel name of a link preview, in
/// characters (F416).
pub const MAX_PREVIEW_LABEL_CHARS: usize = 64;

/// Longest run of combining marks in a text of a link preview (F416).
pub const MAX_PREVIEW_COMBINING_MARKS: usize = 4;

/// Maximum length of the normalised address of a link preview, in
/// characters (F417): percent-encoding makes it longer than the link.
pub const MAX_PREVIEW_ADDRESS_CHARS: usize = 4096;

/// Maximum length of a host name, in characters (F418, F398).
pub const MAX_PREVIEW_HOST_CHARS: usize = 253;

/// Maximum length of the identifier of a link preview picture, in
/// characters (F388).
pub const MAX_PREVIEW_PICTURE_ID_CHARS: usize = 64;

/// Maximum side of the thumbnail of a link preview, in pixels (F388).
pub const MAX_PREVIEW_THUMBNAIL_PIXELS: u64 = 400;

/// Maximum side of the displayed picture of a direct image link, in pixels
/// (F388).
pub const MAX_PREVIEW_PICTURE_PIXELS: u64 = 1_600;

/// Maximum number of domains in the allowed or blocked list of the link
/// previews (F398).
pub const MAX_PREVIEW_DOMAINS: usize = 100;

/// Largest attenuation of a priority speaker, in percent (F437): the others
/// are silent.
pub const MAX_PRIORITY_ATTENUATION_PERCENT: u32 = 100;

/// Step between two attenuations of a priority speaker, in percent (F437).
pub const PRIORITY_ATTENUATION_STEP_PERCENT: u32 = 10;

/// Default attenuation of a priority speaker, in percent (F437).
pub const DEFAULT_PRIORITY_ATTENUATION_PERCENT: u32 = 70;

/// Size of the identifier of a server theme, in bytes.
pub const THEME_ID_BYTES: usize = 16;

/// Maximum size of the values of a theme, in bytes (16 KiB, F499): they fit
/// in a WebSocket frame, JSON escaping included.
pub const MAX_THEME_BYTES: usize = 16 * 1024;

/// Maximum size of the background image of a server theme, in bytes (1 MiB,
/// F502).
pub const MAX_THEME_BACKGROUND_BYTES: u64 = 1024 * 1024;

/// Maximum width or height of the background image of a server theme, in
/// pixels (F502).
pub const MAX_THEME_BACKGROUND_PIXELS: u64 = 2_560;
/// Maximum surface of the background image of a theme, in pixels: that of a
/// 2,560 x 1,440 image (V1.13, X8).
pub const MAX_THEME_BACKGROUND_AREA: u64 = 3_686_400;

/// Most roles of a server, built-in ones included (F592).
pub const MAX_ROLES: usize = 50;

/// Most channels listed by an impact, the total being told beside them (F609).
pub const MAX_IMPACT_CHANNELS: usize = 50;
/// Maximum length of the name of a role, in characters (F592).
pub const MAX_ROLE_NAME_CHARS: usize = 32;
/// Most members told by one `member_roles_changed`: more go in several.
pub const MAX_CHANGED_MEMBERS: usize = 40;
