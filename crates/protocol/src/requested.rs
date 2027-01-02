//! Reading what a client sends, when it can be newer than the server (F624).
//! It is read strictly, but what cannot be read is still answered: with the
//! number of its request, and told apart when this version does not know that
//! kind of request at all.

use serde_json::Value;

use crate::messages::frame::ClientFrame;
use crate::types::values::RequestId;

/// Frame of a client that cannot be read: nothing of it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unreadable frame of a client: {why:?}")]
pub struct UnreadableFrame {
    /// Number of its request, if it can be read.
    pub request_id: Option<RequestId>,
    /// What is wrong with it.
    pub why: Unreadable,
}

/// Why a frame of a client cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    /// Its `type` is not one of this version: the client is newer, or older
    /// than the removal of that request.
    UnknownType,
    /// Anything else: invalid JSON, missing field, unknown or out-of-range
    /// value, in a request of this version.
    Malformed,
}

/// Reads a frame sent by a client.
pub fn read_client_frame(text: &str) -> Result<ClientFrame, UnreadableFrame> {
    serde_json::from_str(text).map_err(|_| unreadable(text))
}

fn unreadable(text: &str) -> UnreadableFrame {
    let frame: Value = serde_json::from_str(text).unwrap_or_default();
    let number = frame.get("request_id").and_then(Value::as_u64);
    let told = frame.get("type").and_then(Value::as_str);
    UnreadableFrame {
        request_id: number
            .and_then(|number| u32::try_from(number).ok())
            .map(RequestId),
        why: match told {
            Some(told) if !REQUESTS.contains(&told) => Unreadable::UnknownType,
            Some(_) | None => Unreadable::Malformed,
        },
    }
}

/// Every `type` of a request of this version.
#[rustfmt::skip]
const REQUESTS: &[&str] = &[
    // ClientMessage
    "auth", "redeem_admin_token", "create_category", "rename_category", "move_category",
    "delete_category", "create_channel", "rename_channel", "move_channel", "delete_channel",
    "join_voice", "leave_voice", "set_self_voice", "sdp_offer", "sdp_answer", "ice_candidate",
    "set_speaking", "server_mute", "move_voice", "remove_from_voice", "start_share",
    "stop_share", "send_message", "edit_message", "delete_message", "fetch_history",
    "mark_read", "add_reaction", "remove_reaction", "clear_reaction", "fetch_reactors",
    "pin_message", "unpin_message", "fetch_pins", "search_messages", "kick", "ban", "unban",
    "set_server_name", "set_server_password",
    // ConfigRequest
    "get_config", "plan_config", "apply_config",
    // FileRequest
    "begin_upload", "cancel_upload", "fetch_gifs", "send_gif", "import_gif", "rename_gif",
    "remove_gif", "set_storage_limits", "set_gif_library", "fetch_storage", "plan_cleanup",
    "apply_cleanup",
    // ProfileRequest
    "set_nickname", "set_status", "set_tagline", "set_links", "clear_tagline", "remove_link",
    "set_avatar", "remove_avatar", "fetch_profile",
    // DirectRequest
    "open_direct", "create_group", "add_participant", "remove_participant",
    "rename_conversation", "leave_conversation", "hide_conversation", "fetch_conversations",
    "typing", "block_user", "unblock_user", "fetch_blocked", "set_direct_policy",
    "search_members", "set_server_photo", "remove_server_photo",
    // LinkPreviewRequest
    "remove_link_preview", "get_link_preview_settings", "set_link_preview_settings",
    // PriorityRequest
    "set_priority_speaker", "set_priority_attenuation",
    // VideoRequest
    "update_share", "start_webcam", "stop_webcam", "set_video_views", "set_video_limits",
    // ThemeRequest
    "set_server_theme", "remove_server_theme", "fetch_server_theme",
    // PlaybackRequest
    "start_playback", "search_playback", "control_playback", "move_playback_entry",
    "clear_playback_queue", "stop_playback", "watch_playback", "unwatch_playback",
    "report_playback", "fetch_playback", "set_playback_enabled", "get_playback_status",
    // MemberRequest
    "fetch_offline_members", "fetch_bans",
    // RoleRequest
    "create_role", "rename_role", "set_role_color", "move_role", "set_role_parent",
    "set_role_right", "delete_role", "grant_role", "revoke_role",
    // SettingsRequest
    "fetch_settings", "set_setting", "reset_setting", "reset_settings", "explain_access",
];

#[cfg(test)]
mod tests;
