//! Protocol errors: type validation errors and error codes sent by the
//! server.

use serde::{Deserialize, Serialize};

use crate::types::avatar::AvatarSize;
use crate::types::binary::ConfigRevision;
use crate::types::files::MaxFileSize;
use crate::types::impact::Impact;
use crate::types::storage::QuotaScope;
use crate::types::values::BanExpiry;

/// Value rejected when constructing a validated type.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ValidationError {
    /// Text too short (in characters).
    #[error("{field}: at least {min} character(s) expected, {actual} received")]
    TooShort {
        /// Name of the field concerned.
        field: &'static str,
        /// Minimum length.
        min: usize,
        /// Length received.
        actual: usize,
    },
    /// Text too long (in characters).
    #[error("{field}: at most {max} character(s) expected, {actual} received")]
    TooLong {
        /// Name of the field concerned.
        field: &'static str,
        /// Maximum length.
        max: usize,
        /// Length received.
        actual: usize,
    },
    /// Forbidden control character (or line break in a single-line text).
    #[error("{field}: control character not allowed")]
    ControlCharacter {
        /// Name of the field concerned.
        field: &'static str,
    },
    /// Whitespace at the start or end of the text, or whitespace-only text.
    #[error("{field}: leading or trailing whitespace")]
    Untrimmed {
        /// Name of the field concerned.
        field: &'static str,
    },
    /// Number outside the allowed range.
    #[error("{field}: {actual} outside {min}..={max}")]
    OutOfRange {
        /// Name of the field concerned.
        field: &'static str,
        /// Lower bound, inclusive.
        min: u64,
        /// Upper bound, inclusive.
        max: u64,
        /// Value received.
        actual: u64,
    },
    /// Number that is not a multiple of the step of the field.
    #[error("{field}: {actual} is not a multiple of {step}")]
    NotAMultiple {
        /// Name of the field concerned.
        field: &'static str,
        /// Step between two allowed values.
        step: u64,
        /// Value received.
        actual: u64,
    },
    /// Element present twice in a list that does not allow duplicates.
    #[error("{field}: duplicate")]
    Duplicate {
        /// Name of the field concerned.
        field: &'static str,
    },
    /// Invalid hexadecimal encoding or wrong length.
    #[error("{field}: {expected_bytes} bytes expected in hexadecimal")]
    InvalidHex {
        /// Name of the field concerned.
        field: &'static str,
        /// Number of bytes expected.
        expected_bytes: usize,
    },
    /// Text that is not an emoji of the table, in its exact form (F205).
    #[error("{field}: unknown or malformed emoji")]
    NotAnEmoji {
        /// Name of the field concerned.
        field: &'static str,
    },
    /// Character outside the alphabet of the field (path separator in a
    /// file name, character outside `A-Z a-z 0-9 _ -` in an opaque text).
    #[error("{field}: forbidden character")]
    ForbiddenCharacter {
        /// Name of the field concerned.
        field: &'static str,
    },
    /// Reserved name (`.` or `..` as a file name, a YouTube mix as a
    /// playlist).
    #[error("{field}: reserved name")]
    ReservedName {
        /// Name of the field concerned.
        field: &'static str,
    },
    /// Fields that contradict each other (message without text nor file,
    /// thumbnail of a file that is not an image, alert below its threshold).
    #[error("{field}: inconsistent fields")]
    Inconsistent {
        /// Name of the field concerned.
        field: &'static str,
    },
    /// Invalid base64url encoding or wrong length.
    #[error("{field}: {expected_bytes} bytes expected in base64url")]
    InvalidBase64 {
        /// Name of the field concerned.
        field: &'static str,
        /// Number of bytes expected.
        expected_bytes: usize,
    },
}

/// Error code returned by the server in `ServerMessage::Error`.
///
/// In JSON, the object carries a `code` field (e.g. `{"code":"forbidden"}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum ErrorCode {
    /// The client announces a protocol version that the server no longer
    /// speaks: it is the one to update (F623).
    UnsupportedVersion {
        /// Version spoken by the server.
        server_version: u32,
    },
    /// Unreadable frame: invalid JSON, missing field, unknown or out-of-range
    /// value.
    MalformedMessage,
    /// This server does not know this type of request: the client is newer
    /// (F624). Nothing is done.
    UnsupportedRequest,
    /// A message other than `auth` was received before authentication.
    AuthRequired,
    /// `auth` received while the session is already authenticated.
    AlreadyAuthenticated,
    /// Invalid challenge signature or invalid public key.
    AuthenticationFailed,
    /// Wrong server password.
    WrongPassword,
    /// Protected server and no password provided (F66).
    PasswordRequired,
    /// Nickname already bound to another identity, ignoring case (F04):
    /// at the first connection of an identity, or to `set_nickname`
    /// without closing the session (F278).
    NicknameTaken,
    /// The identity is banned (F41).
    Banned {
        /// End of the ban.
        expiry: BanExpiry,
    },
    /// Maximum number of connected users reached.
    ServerFull,
    /// Too many failed connection attempts from this IP address.
    TooManyAttempts {
        /// Delay before being able to retry, in seconds.
        retry_after_secs: u64,
    },
    /// Authentication did not complete within the allotted time.
    HandshakeTimeout,
    /// Action refused by permissions, on a target the caller can see:
    /// action that no role of the caller allows (channels, categories,
    /// server name and password, configuration, roles, kick and ban,
    /// deleting another user's message, another user's voice or share,
    /// emoji removed for everyone, pin); action against an admin, or against
    /// someone who has the same right (F594, F598); role that gives more than
    /// the caller has;
    /// editing another user's message, admin included; muting, moving or
    /// removing oneself from voice; screen share refused by the channel
    /// setting; chat of a restricted channel where one is only a voice
    /// guest; managing a group without being its manager; deleting another
    /// participant's message or removing an emoji for everyone in a
    /// conversation; the picture or the theme of the server set, removed or
    /// uploaded by a member. A target the caller cannot see answers
    /// [`Self::NotFound`].
    Forbidden,
    /// Channel, category, message or user not found; conversation the
    /// caller does not take part in, admin included.
    NotFound,
    /// Action impossible in the current state (e.g. SDP offer outside a voice
    /// channel, text sent to a channel that does not accept chat, direct
    /// message or block of oneself, `typing` in a channel; role deleted, moved
    /// or given while it is a built-in one, name of a role already taken, 51st
    /// role, last admin demoted).
    InvalidState,
    /// Wrong or already used admin token (F42).
    InvalidAdminToken,
    /// The channel already carries the maximum number of screen shares (F118).
    ShareLimitReached,
    /// The channel already carries the maximum number of webcams set by the
    /// admin (F470).
    WebcamLimitReached,
    /// TOML configuration rejected (syntax, out-of-range value, unknown or
    /// duplicate identifier, last admin removed, `[network]` modified).
    InvalidConfig {
        /// Offending line, counted from 1; `null` if unknown.
        line: Option<u32>,
        /// Reason, in plain language.
        message: String,
    },
    /// The state has changed since the base revision of the TOML.
    ConfigConflict {
        /// Current revision.
        revision: ConfigRevision,
    },
    /// The plan deletes something and deletions are refused (F89).
    DeletionsNotAllowed,
    /// The current configuration exceeds the size of a `ConfigText`.
    ConfigTooLarge,
    /// The message already carries 5 different emojis (F209).
    ReactionLimitReached,
    /// The channel already carries 50 pinned messages (F217).
    PinLimitReached,
    /// The channel accepts no file from this user (F236).
    FilesNotAllowed,
    /// File above the maximum size (F234).
    FileTooLarge {
        /// Current maximum size.
        max_bytes: MaxFileSize,
    },
    /// Total quota or quota of the member reached (F259).
    StorageQuotaReached {
        /// Quota reached.
        scope: QuotaScope,
    },
    /// The session already has `MAX_PENDING_UPLOADS` pending uploads.
    TooManyUploads,
    /// Upload unknown, of another session, of another target, or already
    /// erased.
    UnknownUpload,
    /// The file or its thumbnail is not fully received yet.
    UploadIncomplete,
    /// The GIF library is disabled (F252).
    GifLibraryDisabled,
    /// The imported file is not a GIF (F251).
    NotAGif,
    /// The total quota is set by an environment variable of the server:
    /// `set_storage_limits` cannot change it (F271).
    TotalQuotaLocked,
    /// The targeted part of the profile is disabled by the server (F312).
    ProfilePartDisabled,
    /// Profile picture above 256 KiB (F298).
    AvatarTooLarge {
        /// Maximum size of a profile picture.
        max_bytes: AvatarSize,
    },
    /// The received file is neither a PNG, nor a JPEG, nor a WebP (F298); for
    /// the background image of a theme, neither a PNG nor a JPEG (F507).
    NotAnImage,
    /// No direct message possible with this member: one of the two blocked
    /// the other, the member refuses direct messages, or is banned (F336,
    /// F337, F339). The code does not say which.
    DirectUnavailable,
    /// Direct message whose other member is banned (F332).
    ConversationReadOnly,
    /// Direct messages are disabled by the server (F340).
    DirectMessagesDisabled,
    /// Groups are disabled by the server (F340).
    GroupsDisabled,
    /// The group already has 10 participants (F318).
    ConversationFull,
    /// A member would take part in more than 100 groups (F318).
    ConversationLimitReached,
    /// 100 members already blocked (F335).
    BlockLimitReached,
    /// The picture of the server is disabled (F366).
    ServerPhotoDisabled,
    /// The values of the theme are refused by the check the client also runs,
    /// or they name an image that is not given, or the reverse (F507).
    InvalidTheme,
    /// Background image of a theme above 1 MiB (F507).
    BackgroundTooLarge,
    /// The parent asked for a role is that role itself, or one that already
    /// has its rights (F592).
    RoleCycle,
    /// The change would show a channel to roles that do not see it today: only
    /// an admin does it (F599).
    ChannelWouldOpen,
    /// The category holds a channel that the caller does not see (F599).
    HoldsHiddenChannel,
    /// The caller would not see the channel they create there (F599).
    ChannelWouldBeHidden,
    /// Nothing is written: the change opens channels to more roles, keeps some
    /// for less time, or deletes a role whose members lose sight of channels
    /// (F596, F609, F614). The same request with the identifier of this impact
    /// as `confirmed` agrees to it; if it would do something else by then, it
    /// answers this again.
    ConfirmationRequired {
        /// What the change would do.
        impact: Box<Impact>,
    },
    /// Internal server error.
    Internal,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}
