//! Protocol errors: type validation errors and error codes sent by the
//! server.

use serde::{Deserialize, Serialize};

use crate::types::binary::ConfigRevision;
use crate::types::values::BanExpiry;

/// Value rejected when constructing a validated type.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ValidationError {
    /// Text too short (in characters).
    #[error("{field} : au moins {min} caractère(s) attendu(s), {actual} reçu(s)")]
    TooShort {
        /// Name of the field concerned.
        field: &'static str,
        /// Minimum length.
        min: usize,
        /// Length received.
        actual: usize,
    },
    /// Text too long (in characters).
    #[error("{field} : au plus {max} caractère(s) attendu(s), {actual} reçu(s)")]
    TooLong {
        /// Name of the field concerned.
        field: &'static str,
        /// Maximum length.
        max: usize,
        /// Length received.
        actual: usize,
    },
    /// Forbidden control character (or line break in a single-line text).
    #[error("{field} : caractère de contrôle interdit")]
    ControlCharacter {
        /// Name of the field concerned.
        field: &'static str,
    },
    /// Whitespace at the start or end of the text, or whitespace-only text.
    #[error("{field} : espaces superflus en début ou en fin")]
    Untrimmed {
        /// Name of the field concerned.
        field: &'static str,
    },
    /// Number outside the allowed range.
    #[error("{field} : {actual} hors de l'intervalle {min}..={max}")]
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
    /// Element present twice in a list that does not allow duplicates.
    #[error("{field} : doublon")]
    Duplicate {
        /// Name of the field concerned.
        field: &'static str,
    },
    /// Invalid hexadecimal encoding or wrong length.
    #[error("{field} : {expected_bytes} octets attendus en hexadécimal")]
    InvalidHex {
        /// Name of the field concerned.
        field: &'static str,
        /// Number of bytes expected.
        expected_bytes: usize,
    },
    /// Text that is not an emoji of the table, in its exact form (F205).
    #[error("{field} : emoji inconnu ou mal écrit")]
    NotAnEmoji {
        /// Name of the field concerned.
        field: &'static str,
    },
}

/// Error code returned by the server in `ServerMessage::Error`.
///
/// In JSON, the object carries a `code` field (e.g. `{"code":"forbidden"}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum ErrorCode {
    /// The client announces a protocol version different from the server's.
    UnsupportedVersion {
        /// Version spoken by the server.
        server_version: u32,
    },
    /// Unreadable frame: invalid JSON, unknown type or out-of-range value.
    MalformedMessage,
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
    /// Nickname already bound to another identity (F04).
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
    /// admin-only action attempted by a member (channels, categories,
    /// server name and password, configuration, roles, kick and ban,
    /// deleting another user's message, another user's voice or share,
    /// emoji removed for everyone, pin);
    /// editing another user's message, admin included; muting, moving or
    /// removing oneself from voice; screen share refused by the channel
    /// setting; chat of a restricted channel where one is only a voice
    /// guest. A target the caller cannot see answers [`Self::NotFound`].
    Forbidden,
    /// Channel, category, message or user not found.
    NotFound,
    /// Action impossible in the current state (e.g. SDP offer outside a voice
    /// channel, text sent to a channel that does not accept chat).
    InvalidState,
    /// Wrong or already used admin token (F42).
    InvalidAdminToken,
    /// The channel already carries the maximum number of screen shares (F118).
    ShareLimitReached,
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
    /// Internal server error.
    Internal,
}
