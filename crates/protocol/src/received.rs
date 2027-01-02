//! Reading what a server sends, to a client or to the music program, when it
//! can be newer than the reader (F622). The only place that tells apart a
//! message of this version, one that it does not know, which is ignored and
//! noted in the log, and a malformed one, after which the connection closes.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::companion::ToCompanion;
use crate::known::is_known;
use crate::messages::server::ServerMessage;
use crate::types::direct::ConversationKind;
use crate::types::emoji::Emoji;
use crate::types::link_preview::PreviewKind;
use crate::types::playback::PlaybackMedia;
use crate::types::values::RequestId;
use crate::types::video::VideoKind;
use crate::types::voice::MediaSession;

/// Longest name of something unknown in the log, in characters.
const MAX_NOTED_CHARS: usize = 64;

/// Most different unknown things noted for a connection.
const MAX_NOTED: usize = 64;

/// Message of a known type that cannot be read: the connection closes.
#[derive(Debug, thiserror::Error)]
#[error("malformed message, type {message_type}: {cause}")]
pub struct Malformed {
    message_type: &'static str,
    cause: serde_json::Error,
}

/// What the music program has to act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompanionOrder {
    /// A message of this version.
    Known(ToCompanion),
    /// A request that this version does not know: it is answered `failed`, so
    /// that the server does not wait for nothing.
    UnknownRequest(RequestId),
}

/// The number of an unknown message, when it waits for an answer.
#[derive(Deserialize)]
struct Numbered {
    request_id: RequestId,
}

/// Reader of the messages of one connection.
#[derive(Debug, Default)]
pub struct MessageReader {
    /// Unknown things already in the log: a server can send the same one many
    /// times a minute.
    noted: BTreeSet<String>,
}

impl MessageReader {
    /// Reads a message sent to a client. `None`: this version does not know
    /// it, and there is nothing to do.
    pub fn read_server_message(&mut self, text: &str) -> Result<Option<ServerMessage>, Malformed> {
        self.read(text, &SERVER_MESSAGES)
    }

    /// Reads a message sent to the music program, like
    /// [`Self::read_server_message`], but for an unknown message that carries a
    /// `request_id`: it waits for an answer.
    pub fn read_to_companion(&mut self, text: &str) -> Result<Option<CompanionOrder>, Malformed> {
        if let Some(message) = self.read(text, &TO_COMPANION)? {
            return Ok(Some(CompanionOrder::Known(message)));
        }
        let numbered = serde_json::from_str::<Numbered>(text).ok();
        Ok(numbered.map(|unknown| CompanionOrder::UnknownRequest(unknown.request_id)))
    }

    fn read<M: DeserializeOwned>(
        &mut self,
        text: &str,
        vocabulary: &Vocabulary,
    ) -> Result<Option<M>, Malformed> {
        let cause = match serde_json::from_str(text) {
            Ok(message) => return Ok(Some(message)),
            Err(cause) => cause,
        };
        let message: Value = serde_json::from_str(text).unwrap_or_default();
        match vocabulary.unknown_in(&message) {
            Ok(unknown) => {
                self.note(unknown);
                Ok(None)
            }
            Err(message_type) => Err(Malformed {
                message_type,
                cause,
            }),
        }
    }

    fn note(&mut self, unknown: String) {
        let name: String = unknown.chars().take(MAX_NOTED_CHARS).collect();
        if self.noted.len() < MAX_NOTED && !self.noted.contains(&name) {
            tracing::info!("the server is newer, message ignored: {name:?}");
            self.noted.insert(name);
        }
    }
}

/// What a kind of connection can say in this version.
struct Vocabulary {
    /// Every `type`.
    types: &'static [&'static str],
    /// Messages that are about one thing, named by a word.
    subjects: &'static [Subject],
}

impl Vocabulary {
    /// What an unreadable message has that this version does not know; else
    /// its type, for the error.
    fn unknown_in(&self, message: &Value) -> Result<String, &'static str> {
        let Some(told) = message.get("type").and_then(Value::as_str) else {
            return Err("none");
        };
        let Some(message_type) = self.types.iter().find(|known| **known == told) else {
            return Ok(told.to_owned());
        };
        self.subjects
            .iter()
            .filter(|subject| subject.message_type == *message_type)
            .filter_map(|subject| message.pointer(subject.at)?.as_str().zip(Some(subject)))
            .find(|(word, subject)| !(subject.is_known)(word))
            .map(|(word, _)| format!("{message_type} {word}"))
            .ok_or(message_type)
    }
}

/// A message that is only about one thing: about one that this version does
/// not know, there is nothing to do.
struct Subject {
    message_type: &'static str,
    /// Where the word that names it is, as a JSON pointer.
    at: &'static str,
    is_known: fn(&str) -> bool,
}

const fn about(
    message_type: &'static str,
    at: &'static str,
    is_known: fn(&str) -> bool,
) -> Subject {
    Subject {
        message_type,
        at,
        is_known,
    }
}

const SERVER_MESSAGES: Vocabulary = Vocabulary {
    #[rustfmt::skip]
    types: &[
        // ServerMessage
        "hello", "welcome", "ack", "error", "disconnected", "user_connected",
        "user_disconnected", "server_renamed", "server_access_changed", "view_refreshed",
        "layout_changed", "voice_joined", "voice_left", "self_voice_changed",
        "speech_right_changed", "sdp_offer", "sdp_answer", "ice_candidate", "voice_track",
        "speaking_changed", "server_mute_changed", "voice_moved", "share_started",
        "share_stopped", "message_created", "message_edited", "message_deleted",
        "history", "reaction_changed", "reaction_cleared", "reactors", "message_pinned",
        "message_unpinned", "pins", "search_results", "upload_ready", "gifs",
        "file_limits_changed", "gif_library_changed", "storage", "cleanup_plan",
        "cleanup_applied", "history_reset", "storage_alert",
        // ConfigEvent
        "config", "config_plan", "config_applied",
        // ProfileEvent
        "nickname_changed", "status_changed", "profile_changed", "profile_moderated",
        "avatar_changed", "profile", "profile_features_changed", "member_count_changed",
        // DirectEvent
        "conversation", "conversations", "conversation_opened", "conversation_updated",
        "conversation_closed", "typing", "read_receipt", "blocked_users", "members",
        "server_photo_changed", "server_features_changed",
        // LinkPreviewEvent
        "link_preview_added", "link_preview_removed", "link_preview_moderated",
        "link_preview_settings",
        // PriorityEvent
        "priority_speaker_changed", "priority_attenuation_changed",
        // VideoEvent
        "share_updated", "webcam_started", "webcam_stopped", "video_versions_wanted",
        "video_views_served", "share_watchers", "video_limits_changed",
        // ThemeEvent
        "server_theme", "server_theme_changed",
        // PlaybackEvent
        "playback_changed", "playback_queue_changed", "playback_stopped",
        "playback_queued", "playback_failed", "playback_search_results",
        "playback_status",
        // MemberEvent
        "offline_members", "bans", "members_changed",
        // RoleEvent
        "roles_changed", "member_roles_changed",
        // SettingsEvent
        "settings", "access_explained", "settings_changed",
    ],
    subjects: &[
        about("playback_changed", "/media", is_known::<PlaybackMedia>),
        about(
            "playback_queue_changed",
            "/media",
            is_known::<PlaybackMedia>,
        ),
        about("reaction_changed", "/emoji", is_known::<Emoji>),
        about("reaction_cleared", "/emoji", is_known::<Emoji>),
        about("sdp_offer", "/session", is_known::<MediaSession>),
        about("sdp_answer", "/session", is_known::<MediaSession>),
        about("ice_candidate", "/session", is_known::<MediaSession>),
        about(
            "conversation_opened",
            "/conversation/kind",
            is_known::<ConversationKind>,
        ),
        about(
            "link_preview_added",
            "/preview/content/kind",
            is_known::<PreviewKind>,
        ),
        about("video_versions_wanted", "/kind", is_known::<VideoKind>),
    ],
};

const TO_COMPANION: Vocabulary = Vocabulary {
    #[rustfmt::skip]
    types: &[
        "hello", "accepted", "refused", "replaced", "describe", "search", "list", "open",
        "read", "close",
    ],
    subjects: &[],
};

#[cfg(test)]
mod tests;
