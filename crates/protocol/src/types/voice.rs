//! Voice: WebRTC sessions of a participant, microphone muting by an admin
//! (F108), chosen microphone/headset state (F140) and reasons for
//! presences (F136).

use serde::{Deserialize, Serialize};

/// WebRTC session targeted by signalling (`sdp_offer`, `sdp_answer`,
/// `ice_candidate`). In JSON: `"voice"` or `"screen"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaSession {
    /// Voice session: voice sent and voice of the other participants.
    Voice,
    /// "Screen" session: shares sent and watched (F117, F120).
    Screen,
}

/// Microphone muted or not by an admin (F108). In JSON: `"muted"` or
/// `"unmuted"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerMute {
    /// The server drops the user's voice.
    Muted,
    /// Nothing is muted by the server; default value.
    #[default]
    Unmuted,
}

/// Microphone and headset chosen by the user themselves (F140). In JSON:
/// `"open"`, `"muted"` or `"deafened"`.
///
/// This is display only: the server mutes nothing. `Deafened` means
/// microphone and headset both off; "headset off, microphone open" does
/// not exist.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelfVoice {
    /// Microphone and headset on; default value.
    #[default]
    Open,
    /// Microphone off, headset on.
    Muted,
    /// Microphone and headset off.
    Deafened,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// May a user speak where they are in voice (F605)? In JSON: `"allowed"` or
/// `"listen_only"`.
///
/// Apart from [`ServerMute`]: one is the right to speak in this channel, the
/// other the microphone that a moderator muted; finding one again does not give
/// the other back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeechRight {
    /// They may speak.
    Allowed,
    /// They only listen: the server drops their voice.
    ListenOnly,
}

/// Reason for arriving in a voice channel (F136). In JSON: `"joined"`
/// or `"moved"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceJoinReason {
    /// `join_voice` by the user.
    Joined,
    /// Moved by an admin (`move_voice`).
    Moved,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Reason for leaving a voice channel (F136). In JSON: `"left"`,
/// `"moved"`, `"removed"`, `"kicked"`, `"banned"`, `"restricted"`,
/// `"disconnected"` or `"deleted"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceLeaveReason {
    /// `leave_voice`, or `join_voice` to another channel.
    Left,
    /// Moved by an admin (`move_voice`).
    Moved,
    /// Removed from voice by an admin (`remove_from_voice`).
    Removed,
    /// Kicked from the server.
    Kicked,
    /// Banned from the server.
    Banned,
    /// Access to the channel lost: channel became restricted, admin
    /// demoted or guest who loses access.
    Restricted,
    /// Connection lost or replaced, server stopped.
    Disconnected,
    /// Channel deleted.
    Deleted,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}
